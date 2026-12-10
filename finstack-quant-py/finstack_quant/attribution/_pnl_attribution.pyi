"""Stub declarations mirroring ``finstack-quant-py/src/bindings/attribution/pnl_attribution.rs``."""

from __future__ import annotations

from collections.abc import Sequence

import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

class PnlAttribution(_FactoryOnly):
    """
    P&L attribution result decomposing total P&L into risk factor contributions.

    Factors include carry, rates curves, credit curves, inflation, correlations,
    FX, volatility, cross-factor interactions, model parameters, market scalars,
    and residual.

    Construct via :meth:`from_json` or the :func:`attribute_pnl` helper.

    Examples
    --------
    >>> from finstack_quant.attribution import PnlAttribution
    >>> try:
    ...     PnlAttribution.from_json("{}")
    ... except ValueError as exc:
    ...     "total_pnl" in str(exc)
    True
    """

    @staticmethod
    def from_json(json: str) -> PnlAttribution:
        """
        Deserialize a ``PnlAttribution`` from JSON.

        Parameters
        ----------
        json : str
            JSON string (the ``attribution`` field from an
            ``AttributionResultEnvelope``).

        Returns
        -------
        PnlAttribution
            Parsed ``PnlAttribution`` instance.

        Examples
        --------
        >>> from finstack_quant.attribution import PnlAttribution
        >>> try:
        ...     PnlAttribution.from_json("{}")
        ... except ValueError as exc:
        ...     "total_pnl" in str(exc)
        True

        Raises
        ------
        ValueError
            If ``json`` is malformed or omits fields required by the P&L
            attribution schema.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def total_pnl(self) -> float:
        """
        Total P&L amount (val_t1 − val_t0 + intra-period economic cash).

        For methods that follow the total-return convention (parallel,
        waterfall, Taylor), ``total_pnl`` includes income and principal
        received in the period. Use :attr:`mark_to_market_pnl` for the raw price change.

        Returns
        -------
        float
            Total P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mark_to_market_pnl(self) -> float | None:
        """
        Raw mark-to-market P&L: ``val_t1 − val_t0`` with no cashflow adjustment.

        When the attribution method added period economic cash to ``total_pnl`` (the
        standard total-return convention), this field still reports the raw
        mark-to-market change so a downstream consumer can reconcile against
        their own computation. ``None`` when the attribution path did not
        supply the raw mark-to-market change.

        Returns
        -------
        float or None
            Raw MTM P&L in :attr:`currency`, or ``None`` when not stored.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pv_t0(self) -> float | None:
        """
        Present value at T₀ on the T₀ market: the opening endpoint.

        ``mark_to_market_pnl == pv_t1 - pv_t0``, and ``total_pnl`` adds the
        period cash receipts. After a target-currency translation this is the
        opening value converted at T₀ FX.

        Returns
        -------
        float or None
            Opening present value in :attr:`currency`, or ``None`` when the
            result was not produced from two endpoint valuations in that
            currency (for example a payload written before the field existed).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pv_t1(self) -> float | None:
        """
        Present value at T₁ on the T₁ market: the closing endpoint.

        After a target-currency translation this is the closing value
        converted at T₁ FX.

        Returns
        -------
        float or None
            Closing present value in :attr:`currency`, or ``None`` under the
            same conditions as :attr:`pv_t0`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def carry(self) -> float:
        """
        Carry (theta + accruals) P&L amount.

        Returns
        -------
        float
            Carry bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rates_curves_pnl(self) -> float:
        """
        Interest rate curves P&L amount.

        Returns
        -------
        float
            Rates-curve bucket P&L in :attr:`currency`. Use
            :meth:`to_long_table` for per-curve and per-tenor detail.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def credit_curves_pnl(self) -> float:
        """
        Credit hazard curves P&L amount.

        Returns
        -------
        float
            Credit-curve bucket P&L in :attr:`currency`. Use
            :meth:`to_credit_factor_table` when a credit factor model was
            supplied.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def inflation_curves_pnl(self) -> float:
        """
        Inflation curves P&L amount.

        Returns
        -------
        float
            Inflation-curve bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlations_pnl(self) -> float:
        """
        Base correlation curves P&L amount.

        Returns
        -------
        float
            Correlation-curve bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_pnl(self) -> float:
        """
        FX rate changes P&L amount.

        Pricing-impact FX P&L for cross-currency instruments. For pure
        single-currency instruments this is zero.

        Returns
        -------
        float
            FX pricing bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def fx_translation_pnl(self) -> float:
        """
        FX translation P&L amount.

        Reporting-currency FX P&L when ``AttributionInputs.target_currency`` was
        supplied and differs from native. Equals
        ``val_t0_native × (T1_fx − T0_fx)``. Zero by default.

        Returns
        -------
        float
            Translation bucket P&L in the reporting currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def vol_pnl(self) -> float:
        """
        Implied volatility changes P&L amount.

        Returns
        -------
        float
            Volatility bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cross_factor_pnl(self) -> float:
        """
        Cross-factor interaction P&L amount.

        Returns
        -------
        float
            Cross-factor bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def model_params_pnl(self) -> float:
        """
        Model parameters P&L amount.

        Returns
        -------
        float
            Model-parameter bucket P&L in :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def market_scalars_pnl(self) -> float:
        """
        Market scalars P&L amount.

        Returns
        -------
        float
            Market-scalar bucket P&L in :attr:`currency` (dividends, repo, etc.).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def residual(self) -> float:
        """
        Residual (unexplained) P&L amount.

        Returns
        -------
        float
            ``total_pnl`` minus the sum of explained factor buckets, in
            :attr:`currency`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        Currency code for all P&L amounts.

        Returns
        -------
        str
            Currency code for all P&L amounts.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def instrument_id(self) -> str:
        """
        Identifier of the instrument whose P&L was attributed.

        Returns
        -------
        str
            Identifier of the instrument whose P&L was attributed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def method(self) -> str:
        """
        Canonical attribution method name (``parallel``, ``waterfall``,
        ``metrics_based``, or ``taylor``).

        Returns
        -------
        str
            Canonical attribution method name (``parallel``, ``waterfall``,

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def t0(self) -> datetime.date:
        """
        Start date (T₀).

        Returns
        -------
        datetime.date
            Opening valuation date of the attribution window.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def t1(self) -> datetime.date:
        """
        Closing date of the attribution window, at which the ending P&L is
        struck (T₁).

        Returns
        -------
        datetime.date
            Calendar date, strictly after :attr:`t0`. All explained and
            residual P&L components describe the move from ``t0`` to this
            date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def required_metrics(self) -> list[str]:
        """
        Risk metric ids the attribution method consumes.

        Returns
        -------
        list[str]
            Canonical snake-case metric ids (``theta``, ``dv01``, ``cs01``,
            ``bucketed_dv01``, ``bucketed_cs01``, ``vega``, ... plus second-order terms) for
            ``metrics_based``; an empty list for the repricing methods, which
            use no pre-computed metrics.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def num_repricings(self) -> int:
        """
        Number of repricings performed.

        Returns
        -------
        int
            Number of repricings performed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def residual_pct(self) -> float | None:
        """
        Residual as percentage of total P&L.

        Returns
        -------
        float or None
            Residual as a percentage of total P&L (``25.0`` = 25%), or
            ``None`` when total P&L is effectively zero (the share is
            undefined; judge the absolute ``residual``) or the residual could
            not be computed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def notes(self) -> list[str]:
        """
        Diagnostic notes and warnings.

        Returns
        -------
        list[str]
            Diagnostic notes and warnings.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def result_invalid(self) -> bool:
        """
        True when attribution was flagged invalid and residual checks should fail.

        Returns
        -------
        bool
            True when attribution was flagged invalid and residual checks should fail.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tolerance_abs(self) -> float:
        """
        Absolute tolerance used for residual validation.

        Returns
        -------
        float
            The stored ``meta.tolerance_abs`` threshold for this attribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tolerance_pct(self) -> float:
        """
        Percentage tolerance used for residual validation.

        Returns
        -------
        float
            The stored ``meta.tolerance_pct`` threshold for this attribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rounding(self) -> dict[str, Any]:
        """
        Rounding context in force for the attribution run.

        Returns
        -------
        dict[str, Any]
            Serde-shaped rounding-context payload (policy stamp).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def fx_policy(self) -> dict[str, Any] | None:
        """
        FX policy metadata stamped on the attribution.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped FX policy payload, or ``None`` when no FX
            conversions were applied.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def execution_policy(self) -> str | None:
        """
        Execution policy the attribution ran under.

        Returns
        -------
        str or None
            ``"serial"`` or ``"parallel"``, or ``None`` for methods without a
            policy knob (metrics-based).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def waterfall_steps(self) -> list[dict[str, Any]]:
        """
        Ordered waterfall repricing steps, in the order the factors were applied.

        Each step holds the running present value before and after one factor
        moved from its T₀ to its T₁ state, so ``step_pnl == pv_after -
        pv_before``, the first ``pv_before`` is :attr:`pv_t0` and each
        ``pv_after`` is the next step's ``pv_before``. Every factor bucket
        equals its step's ``step_pnl`` except :attr:`carry`, which adds the
        period cash receipts (``total_pnl - mark_to_market_pnl``). A credit
        hierarchy cascade is one ``credit_curves`` step; its sub-steps are in
        :attr:`credit_factor_detail`. After a target-currency translation the
        step values are converted at T₁ FX, so the first ``pv_before`` is
        ``pv_t0 + fx_translation_pnl``.

        Returns
        -------
        list[dict[str, Any]]
            Serde-shaped ``WaterfallStep`` rows with ``step_index``,
            ``factor`` (snake-case factor name), ``pv_before``, ``pv_after``
            and ``step_pnl``; money values are ``{"amount", "currency"}``
            dicts with a decimal-string amount. Empty unless the waterfall
            method produced the result.

        Raises
        ------
        ValueError
            If the rows cannot be converted to Python objects.
        """
        ...

    @property
    def sensitivity_steps(self) -> list[dict[str, Any]]:
        """
        The working behind each Taylor or metrics-based factor, in the order computed.

        A row's contribution to its factor bucket is ``explained_pnl +
        gamma_pnl``. A scalar row has ``sensitivity`` and ``market_move`` with
        ``explained_pnl = sensitivity * market_move``; a key-rate row has
        ``buckets`` whose ``sensitivity * market_move`` products sum to
        ``explained_pnl``; a second-order-only row (metrics-based convexity,
        gamma or volga) has ``market_move`` and ``gamma_pnl`` with a zero
        ``explained_pnl``; a repriced row has ``repriced_pv``, where
        ``explained_pnl = pv_t1 - repriced_pv`` (for the Taylor ``Theta`` row,
        ``repriced_pv - pv_t0`` plus the period cash receipts; after a
        target-currency translation use ``pv_t0 + fx_translation_pnl`` in
        place of ``pv_t0``, because row amounts are converted at T₁ FX).

        ``move_unit`` is ``"basis_point"`` for rates, credit and inflation
        rows, ``"vol_point"`` (0.01 of absolute volatility) for
        volatility rows, ``"percent"`` for the metrics-based FX row and
        ``"price_unit"`` for spot rows; sensitivities are currency amounts per
        one such unit. Metrics-based carry and cross-factor P&L have no rows
        (see :attr:`carry_detail` and :attr:`cross_factor_detail`).

        Returns
        -------
        list[dict[str, Any]]
            Serde-shaped ``SensitivityStep`` rows with ``factor`` and
            ``explained_pnl`` and, where they apply, ``move_unit``,
            ``sensitivity``, ``market_move``, ``buckets`` (``tenor_years``,
            ``sensitivity``, ``market_move``), ``repriced_pv`` and
            ``gamma_pnl``; money values are ``{"amount", "currency"}`` dicts
            with a decimal-string amount. Empty for the parallel and waterfall
            methods.

        Raises
        ------
        ValueError
            If the rows cannot be converted to Python objects.
        """
        ...

    @property
    def carry_detail(self) -> dict[str, Any] | None:
        """
        Gross carry decomposition detail payload; funding is a separate financing overlay.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CarryDetail`` (``total``, ``coupon_income``,
            ``pull_to_par``, ``roll_down``, ``funding_cost``), or ``None``
            when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def rates_detail(self) -> dict[str, Any] | None:
        """
        Rates-curves detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``RatesCurvesAttribution`` (``by_curve``,
            ``by_tenor``, ``discount_total``, ``forward_total``), or ``None``
            when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def credit_detail(self) -> dict[str, Any] | None:
        """
        Credit-curves detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CreditCurvesAttribution`` (``by_curve``,
            ``by_tenor``), or ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def inflation_detail(self) -> dict[str, Any] | None:
        """
        Inflation-curves detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``InflationCurvesAttribution`` (``by_curve``,
            optional ``by_tenor``), or ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def correlations_detail(self) -> dict[str, Any] | None:
        """
        Base-correlation detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CorrelationsAttribution`` (``by_curve``), or
            ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def fx_detail(self) -> dict[str, Any] | None:
        """
        Per-pair FX contribution detail for this attribution result.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``FxAttribution`` (``by_pair`` keyed ``"FROM/TO"``),
            or ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def vol_detail(self) -> dict[str, Any] | None:
        """
        Volatility surface detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``VolAttribution`` (``by_surface``), or ``None``
            when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def cross_factor_detail(self) -> dict[str, Any] | None:
        """
        Cross-factor interaction detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CrossFactorDetail`` (``total``, ``by_pair``), or
            ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def model_params_detail(self) -> dict[str, Any] | None:
        """
        Model-parameter detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``ModelParamsAttribution`` (``prepayment``,
            ``default_rate``, ``recovery_rate``, ``conversion_ratio``,
            ``other``), or ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def scalars_detail(self) -> dict[str, Any] | None:
        """
        Market-scalars detail payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``ScalarsAttribution`` (``dividends``,
            ``inflation``, ``equity_prices``, ``commodity_prices``), or
            ``None`` when not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def credit_factor_detail(self) -> dict[str, Any] | None:
        """
        Credit-factor hierarchy decomposition payload.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CreditFactorAttribution`` (``model_id``,
            ``generic_pnl``, ``levels``, ``adder_pnl_total``,
            ``curve_shape_pnl``, ...), or ``None`` when no
            ``credit_factor_model`` was supplied.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def credit_carry_decomposition(self) -> dict[str, Any] | None:
        """
        Factor-cut decomposition of carry under a credit factor model.

        Returns
        -------
        dict[str, Any] or None
            Serde-shaped ``CreditCarryDecomposition`` (``rates_carry_total``,
            ``credit_carry_total``, ``credit_by_level``), or ``None`` when
            not populated.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def pct_of_total(self, amount: float) -> float | None:
        """
        Share of total P&L, in percent, that an amount represents.

        Computes ``amount / total_pnl * 100`` in Rust; the zero test on
        ``total_pnl`` uses the run's rounding context, as ``residual_pct``
        does. Attribution reports use it for each factor's share of total.

        Parameters
        ----------
        amount : float
            P&L amount in ``total_pnl`` currency units, normally one factor
            field (``carry``, ``rates_curves_pnl``, ``residual``, ...) or
            ``total_pnl`` itself.

        Returns
        -------
        float or None
            Signed percentage points (``25.0`` = 25% of total P&L), or
            ``None`` when ``total_pnl`` is effectively zero and the share is
            undefined.

        Notes
        -----
        This method does not raise; it returns the share or ``None``.
        """
        ...

    def pct_of_total_by_bucket(self) -> list[dict[str, Any]]:
        """
        Every money bucket with its share of total P&L, in the struct's field order.

        Lists the eleven factor buckets and ``residual``, so a report reads the
        buckets from Rust instead of naming them. ``total_pnl``,
        ``mark_to_market_pnl``, ``pv_t0`` and ``pv_t1`` are not buckets.

        Returns
        -------
        list[dict[str, Any]]
            One record per bucket: ``field`` (the attribute's wire name),
            ``amount`` (``{"amount": str, "currency": str}`` in the ``total_pnl``
            currency) and ``pct_of_total`` (signed percentage points, or ``None``
            when ``total_pnl`` is effectively zero).

        Notes
        -----
        This method does not raise.
        """
        ...

    def residual_within_tolerance(
        self,
        pct_tolerance: float | None = None,
        abs_tolerance: float | None = None,
    ) -> bool:
        """
        Check if residual is within tolerance.

        Parameters
        ----------
        pct_tolerance : float or None
            Percentage tolerance (e.g. 0.1 for 0.1%).
            Defaults to the attribution's stored ``meta.tolerance_pct``.
        abs_tolerance : float or None
            Absolute tolerance (e.g. 100.0 for $100).
            Defaults to the attribution's stored ``meta.tolerance_abs``.

        Returns
        -------
        bool
            ``True`` if residual is within tolerance.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def validate_currencies(self) -> None:
        """
        Validate that every monetary value matches ``total_pnl.currency``.

        Useful before building a DataFrame or summing across instruments.

        Raises
        ------
        ValueError
            When any headline, factor, residual, detail, or diagnostic amount
            differs from ``total_pnl.currency``.

        """
        ...

    def explain(self, show_zeros: bool = False) -> str:
        """
        Human-readable tree explanation of the factor breakdown.

        Parameters
        ----------
        show_zeros : bool, default False
            ``False`` omits zero-valued factors; ``True`` lists every
            factor, which helps verify that all factors were computed.

        Returns
        -------
        str
            Multi-line string with tree structure showing the P&L breakdown.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    @staticmethod
    def compare(attributions: Sequence[PnlAttribution]) -> ArrowTable:
        """Collect one wide row per result in input order.

        Parameters
        ----------
        attributions : Sequence[PnlAttribution]
            Ordered typed result objects. Each row carries its own reporting currency, method, dates and factor contributions. Every row must pass the same currency validation as ``to_arrow``.

        Returns
        -------
        ArrowTable
            Wide table in the ``to_arrow`` column order. An empty sequence
            returns a zero-row table with the standard identity columns.

        Raises
        ------
        TypeError
            If the input is not a sequence of typed results.
        ValueError
            If a result cannot be projected as a wide row.

        Examples
        --------
        >>> from finstack_quant.attribution import PnlAttribution
        >>> PnlAttribution.compare([]).num_rows == 0
        True
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export attribution as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns include ``instrument_id``, ``method``, ``t0``, ``t1``,
        ``currency``, ``total_pnl``, ``mark_to_market_pnl`` (nullable),
        ``pv_t0`` and ``pv_t1`` (the endpoint present values, nullable), all
        factor P&L amounts, ``residual``, ``residual_pct``,
        ``num_repricings``, and ``result_invalid``.

        Returns
        -------
        ArrowTable
            Single-row Arrow table.

        Raises
        ------
        ValueError
            If any headline, factor, residual, detail, or diagnostic amount
            uses a currency different from ``total_pnl.currency``, or the
            result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export attribution as a single-row pandas DataFrame.

        Columns include ``instrument_id``, ``method``, ``t0``, ``t1``,
        ``currency``, ``total_pnl``, ``mark_to_market_pnl`` (nullable),
        ``pv_t0`` and ``pv_t1`` (the endpoint present values, nullable), all
        factor P&L amounts, ``residual``, ``residual_pct``,
        ``num_repricings``, and ``result_invalid``.

        Returns
        -------
        pd.DataFrame
            Single-row DataFrame.

        Raises
        ------
        ValueError
            If any headline, factor, residual, detail, or diagnostic amount
            uses a currency different from ``total_pnl.currency``.
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export attribution as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Single-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ValueError
            If currency validation fails.
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export attribution as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ValueError
            If currency validation fails.
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def to_long_table(self) -> ArrowTable:
        """
        Export every populated detail breakdown as one long-format :class:`~finstack_quant.core.table.ArrowTable`.

        Columns:
            kind: dotted-path identifier (e.g. ``"rates.by_curve"``,
                ``"rates.by_tenor"``, ``"credit.by_curve"``, ``"fx.by_pair"``,
                ``"vol.by_surface"``, ``"cross_factor.by_pair"``,
                ``"scalars.dividends"``, ``"credit_factor.generic"``,
                ``"credit_factor.level"``, ``"credit_factor.adder"``,
                ``"credit_factor.curve_shape"``,
                ``"carry.coupon_income"``, ``"credit_carry.rates_total"``,
                ``"credit_carry.credit_total"``, ``"credit_carry.level"``, ...).
            factor: parent factor family (``"rates"``, ``"credit"``, ``"fx"``,
                ``"vol"``, ``"cross_factor"``, ``"scalars"``,
                ``"credit_factor"``, ``"credit_carry"``, ``"carry"``,
                ``"inflation"``, ``"correlations"``, ``"model_params"``).
            sub: ``kind`` with the ``factor.`` prefix removed
                (``"by_curve"``, ``"coupon_income.rates"``).
            key_a: primary identifier (curve_id, pair label, vol_surface_id,
                equity_id, level_name, sub-component name).
            key_b: secondary key when present (tenor, ``to``-currency, bucket
                path); ``None`` otherwise.
            level: ``"leaf"`` for the factor's additive rows (the leaf rows of
                a factor sum to its aggregate field) or ``"breakdown"`` for a
                drill-down that must not be summed with them.
            amount: float P&L amount.
            currency: 3-letter currency code.

        Returns an empty table (zero rows, schema columns present) when no
        detail breakdown was populated.

        Returns
        -------
        ArrowTable
            Long-format Arrow table.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_waterfall_steps_table(self) -> ArrowTable:
        """
        Export the waterfall step chain as an :class:`~finstack_quant.core.table.ArrowTable`, one row per step in the order applied.

        Columns: ``step_index``, ``factor`` (snake-case factor name such as
        ``"rates_curves"``), ``pv_before``, ``pv_after``, ``step_pnl``
        (``pv_after - pv_before``) and ``currency``. The first ``pv_before``
        is :attr:`pv_t0` and each ``pv_after`` is the next row's
        ``pv_before``. :attr:`carry` is the carry row's ``step_pnl`` plus the
        period cash (``total_pnl - mark_to_market_pnl``); every other factor
        bucket equals its row's ``step_pnl``.

        Returns
        -------
        ArrowTable
            One row per waterfall step with float amounts; zero rows (schema
            columns present) unless the waterfall method produced the result.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def to_sensitivity_steps_table(self) -> ArrowTable:
        """
        Export the working behind each Taylor or metrics-based factor as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``step_index``, ``factor``, ``tenor_years``, ``move_unit``
        (``"basis_point"``, ``"vol_point"``, ``"percent"`` or
        ``"price_unit"``), ``sensitivity`` (currency per one ``move_unit``),
        ``market_move``, ``explained_pnl``, ``gamma_pnl``, ``repriced_pv`` and
        ``currency``.

        Each factor has one factor-level row (``tenor_years`` null) carrying
        its P&L, followed by one row per key-rate bucket (``tenor_years`` set)
        carrying only that bucket's ``sensitivity`` and ``market_move``. P&L
        columns are null on bucket rows, so column sums do not double count.
        ``sensitivity * market_move`` reproduces ``explained_pnl`` on a scalar
        row and, summed over a factor's bucket rows, on a key-rate factor.

        Returns
        -------
        ArrowTable
            Factor and bucket rows with float amounts; zero rows (schema
            columns present) for the parallel and waterfall methods.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def to_carry_detail_table(self) -> ArrowTable:
        """
        Export the carry decomposition as a typed long :class:`~finstack_quant.core.table.ArrowTable`.

        Columns (``kind``, ``factor``, ``sub``, ``key_a``, ``key_b``,
        ``level``, ``amount``, ``currency``) are the same as :meth:`to_long_table`
        but the kind values are limited to the ``"carry.*"`` family.

        Returns an empty table when ``carry_detail`` is not populated.

        Returns
        -------
        ArrowTable
            Carry-decomposition table.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def to_credit_factor_table(self) -> ArrowTable:
        """
        Export the credit-factor hierarchy decomposition as a typed long :class:`~finstack_quant.core.table.ArrowTable`.

        Columns are the same as :meth:`to_long_table`; rows are limited to
        the ``"credit_factor.*"`` family. Includes generic, per-level, adder,
        curve_shape, plus per-bucket and per-issuer rows when present.

        Returns an empty table when ``credit_factor_detail`` is not
        populated (no ``credit_factor_model`` was supplied, or the instrument
        has no resolvable issuer).

        Returns
        -------
        ArrowTable
            Credit-factor table.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def __repr__(self) -> str:
        """Return a debug representation of this attribution.

        Returns
        -------
        str
        """
        ...

    def _repr_html_(self) -> str | None: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
