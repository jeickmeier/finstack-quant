"""
Distressed-exchange hold-versus-tender economics and issuer LME analytics.

Examples
--------
>>> from datetime import date
>>> from finstack_quant.core.money import Money
>>> from finstack_quant.models.credit import liability_management as lm
>>> offer = lm.ExchangeOffer(
...     position_id="loan-42",
...     valuation_date=date(2026, 3, 31),
...     exchange_type="discount",
...     holdout_pv=Money(60, "USD"),
...     replacement_claims_pv=Money(75, "USD"),
...     tender_cash_pv=Money(2, "USD"),
...     equity_pv=Money(3, "USD"),
...     minimum_gain=Money(20, "USD"),
... )
>>> comparison = lm.analyze_exchange_offer(offer)
>>> (comparison.pv_gain.amount, comparison.clears_hurdle)
(20.0, False)

"""

from __future__ import annotations

from datetime import date
from typing import Any, Literal

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable

__all__ = [
    "ExchangeOffer",
    "ExchangeOfferAnalysis",
    "LeverageImpact",
    "LmeAnalysis",
    "LmeTerms",
    "analyze_exchange_offer",
    "analyze_lme",
]

class ExchangeOffer:
    """
    Dated present values for one holder deciding whether to tender an old claim.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.models.credit import liability_management as lm
    >>> offer = lm.ExchangeOffer(
    ...     position_id="loan-42",
    ...     valuation_date=date(2026, 3, 31),
    ...     exchange_type="discount",
    ...     holdout_pv=Money(60, "USD"),
    ...     replacement_claims_pv=Money(75, "USD"),
    ...     tender_cash_pv=Money(2, "USD"),
    ...     equity_pv=Money(3, "USD"),
    ...     minimum_gain=Money(20, "USD"),
    ... )
    >>> offer.holdout_pv.amount
    60.0
    """

    def __init__(
        self,
        *,
        position_id: str,
        valuation_date: date,
        exchange_type: Literal["par_for_par", "discount", "uptier", "downtier"],
        holdout_pv: Money,
        replacement_claims_pv: Money,
        tender_cash_pv: Money,
        equity_pv: Money,
        minimum_gain: Money,
        old_par: Money | None = None,
    ) -> None:
        """
        Validate the comparison for one position, currency and valuation date.

        Supply nonnegative amounts, including explicit zeros for absent
        consideration. Resolve eligibility and proration in advance and
        count each entitlement once.

        Parameters
        ----------
        position_id : str
            Nonblank identifier of the old position used for both choices.
        valuation_date : date
            Common valuation date of the supplied present values.
        exchange_type : str
            Descriptive label, one of ``par_for_par``, ``discount``, ``uptier`` or ``downtier``.
        holdout_pv : Money
            Value of declining the offer including proceeds retained.
        replacement_claims_pv : Money
            Value of the replacement claims including note-form premiums.
        tender_cash_pv : Money
            Separate cash PV including any eligible cash consent fee or accrued interest.
        equity_pv : Money
            Value of any equity or warrants delivered on tender.
        minimum_gain : Money
            Minimum required gain in the same currency. Equality fails the test.
        old_par : Money or None, optional
            Positive old face in the same currency and for the same position.
            Omit to leave the ratio to old face unavailable.

        Raises
        ------
        ValueError
            For missing or unknown fields, invalid amounts, mixed currencies,
            blank position IDs or results outside exact decimal precision.
        """
        ...

    @property
    def position_id(self) -> str:
        """
        Identify the original holder position.

        Returns
        -------
        str
            Nonblank identifier shared by both alternatives.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def valuation_date(self) -> date:
        """
        Read the common valuation date.

        Returns
        -------
        date
            Date on which the supplied cash flows were valued.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def exchange_type(self) -> str:
        """
        Read the exchange structure.

        Returns
        -------
        str
            Canonical structure label retained for provenance.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def holdout_pv(self) -> Money:
        """
        Read the value of holding out.

        Returns
        -------
        Money
            Present value including any proceeds retained by the holder.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def replacement_claims_pv(self) -> Money:
        """
        Read the replacement claims value.

        Returns
        -------
        Money
            Present value of the claims including any note-form premiums.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def tender_cash_pv(self) -> Money:
        """
        Read the value of separate cash payments.

        Returns
        -------
        Money
            Present value of cash paid separately on tender.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def equity_pv(self) -> Money:
        """
        Read the equity consideration.

        Returns
        -------
        Money
            Present value of equity or warrants delivered on tender.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def minimum_gain(self) -> Money:
        """
        Read the strict gain hurdle.

        Returns
        -------
        Money
            Nonnegative minimum gain in the position currency.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def old_par(self) -> Money | None:
        """
        Read the optional face denominator.

        Returns
        -------
        Money | None
            Positive face of the old position or None if omitted.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ExchangeOffer:
        """
        Deserialize a ``ExchangeOffer`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        ExchangeOffer
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``ExchangeOffer`` JSON.

        Examples
        --------
        >>> from datetime import date
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.models.credit import liability_management as lm
        >>> offer = lm.ExchangeOffer(
        ...     position_id="loan-42",
        ...     valuation_date=date(2026, 3, 31),
        ...     exchange_type="discount",
        ...     holdout_pv=Money(60, "USD"),
        ...     replacement_claims_pv=Money(75, "USD"),
        ...     tender_cash_pv=Money(2, "USD"),
        ...     equity_pv=Money(3, "USD"),
        ...     minimum_gain=Money(20, "USD"),
        ... )
        >>> lm.ExchangeOffer.from_json(offer.to_json()) == offer
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class LmeTerms:
    """
    Terms of a liability management exercise, from the issuer's side.

    Amounts are Money in one currency. Decimal strings preserve exact fractions.
    For example, "0.05" represents 5%.
    Supply only the fields of the chosen transaction.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> from finstack_quant.core.money import Money
    >>> terms = liability_management.LmeTerms(
    ...     lme_type="tender_offer",
    ...     notional=Money(100, "USD"),
    ...     purchase_price_fraction="0.8",
    ...     participation_fraction="1.0",
    ... )
    >>> (terms.lme_type, terms.ebitda)
    ('tender_offer', None)
    """

    def __init__(
        self,
        *,
        lme_type: Literal["open_market_repurchase", "tender_offer", "amend_and_extend", "dropdown"],
        notional: Money = ...,
        participation_fraction: str = ...,
        purchase_price_fraction: str = ...,
        fee_fraction: str = ...,
        asset_basis: str = ...,
        transfer_fraction: str = ...,
        currency: str = ...,
        gross_debt: Money | None = None,
        ebitda: Money | None = None,
    ) -> None:
        """
        Build the exercise terms by keyword.

        Parameters
        ----------
        lme_type : str
            Structure of the exercise, as the canonical snake_case label:
            ``open_market_repurchase``, ``tender_offer``, ``amend_and_extend``,
            or ``dropdown``.
        notional : Money
            Positive face amount of the target debt. Required for every debt
            transaction and excluded for dropdowns.
        participation_fraction : str
            Share of principal participating after proration, in [0, 1].
            Required for debt transactions and excluded for dropdowns.
        purchase_price_fraction : str
            Positive price per unit of accepted par, required only for a
            repurchase or tender. A value of 1.05 represents a 5% premium.
        fee_fraction : str
            Nonnegative fee per unit of participating par, required only for
            amend-and-extend. A value of 0.02 represents a 2% fee.
        asset_basis : str
            Nonempty description of the assets subject to transfer,
            required only for a dropdown.
        transfer_fraction : str
            Share of the named asset basis transferred, in [0, 1].
            Required only for a dropdown.
        currency : str
            Currency code for the zero cash and debt amounts, required only for a dropdown.
        gross_debt : Money or None, optional
            Issuer debt including the full target par once. Supply together with EBITDA
            to compute leverage for a debt transaction.
        ebitda : Money or None, optional
            Positive EBITDA for the same issuer perimeter, date basis and currency as gross debt.

        Raises
        ------
        ValueError
            If a field is missing, unknown, inappropriate to the selected
            transaction or outside the permitted range.
        """
        ...

    @property
    def lme_type(self) -> str:
        """
        Structure of the exercise as its snake_case label.

        Returns
        -------
        str
            Structure of the exercise as its snake_case label.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def notional(self) -> Money | None:
        """
        Read the face amount of the target debt.

        Returns
        -------
        Money | None
            Amount in the input currency, unavailable for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def participation_fraction(self) -> str | None:
        """
        Read the participating share of target principal.

        Returns
        -------
        str | None
            Decimal fraction after proration, unavailable for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def purchase_price_fraction(self) -> str | None:
        """
        Read the cash price per unit of accepted par.

        Returns
        -------
        str | None
            Positive decimal fraction for a purchase or tender, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def fee_fraction(self) -> str | None:
        """
        Read the extension fee per unit of participating par.

        Returns
        -------
        str | None
            Nonnegative decimal fraction for amend-and-extend, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def asset_basis(self) -> str | None:
        """
        Read the denominator of the asset transfer.

        Returns
        -------
        str | None
            Asset description for a dropdown, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def transfer_fraction(self) -> str | None:
        """
        Read the transferred share of the named asset basis.

        Returns
        -------
        str | None
            Decimal fraction in [0, 1] for a dropdown, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def currency(self) -> str | None:
        """
        Read the denomination of a dropdown.

        Returns
        -------
        str | None
            Currency code for a transfer, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def gross_debt(self) -> Money | None:
        """
        Read gross debt before the exercise.

        Returns
        -------
        Money | None
            Issuer debt including target par or None when leverage was omitted.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def ebitda(self) -> Money | None:
        """
        EBITDA in the notional's unit, or ``None``.

        Returns
        -------
        Money | None
            EBITDA in the notional's unit, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> LmeTerms:
        """
        Deserialize a ``LmeTerms`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LmeTerms
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LmeTerms`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> from finstack_quant.core.money import Money
        >>> value = liability_management.LmeTerms(
        ...     lme_type="tender_offer",
        ...     notional=Money(100, "USD"),
        ...     purchase_price_fraction="0.8",
        ...     participation_fraction="1.0",
        ... )
        >>> liability_management.LmeTerms.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class ExchangeOfferAnalysis(_FactoryOnly):
    """
    Exact monetary comparison of tender and holdout values for one position.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.models.credit import liability_management as lm
    >>> offer = lm.ExchangeOffer(
    ...     position_id="loan-42",
    ...     valuation_date=date(2026, 3, 31),
    ...     exchange_type="discount",
    ...     holdout_pv=Money(60, "USD"),
    ...     replacement_claims_pv=Money(75, "USD"),
    ...     tender_cash_pv=Money(2, "USD"),
    ...     equity_pv=Money(3, "USD"),
    ...     minimum_gain=Money(20, "USD"),
    ... )
    >>> comparison = lm.analyze_exchange_offer(offer)
    >>> (comparison.pv_gain.amount, comparison.clears_hurdle)
    (20.0, False)
    """

    @property
    def offer(self) -> ExchangeOffer:
        """
        Inspect the comparison basis.

        Returns
        -------
        ExchangeOffer
            The resolved holder position and dated consideration inputs.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def tender_pv(self) -> Money:
        """
        Read the total value received on tender.

        Returns
        -------
        Money
            Exact sum of replacement claims, separate cash and equity PV.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def pv_gain(self) -> Money:
        """
        Read the gain or loss from tendering.

        Returns
        -------
        Money
            Signed tender PV less holdout PV in the position currency.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def breakeven_holdout_pv(self) -> Money:
        """
        Read the holdout PV that makes both alternatives equal.

        Returns
        -------
        Money
            Tender PV before applying the caller's gain hurdle.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def tender_pv_per_old_par(self) -> float | None:
        """
        Read tender PV per unit of old face.

        Returns
        -------
        float | None
            Uncapped ratio, or None when the caller did not supply old par.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def clears_hurdle(self) -> bool:
        """
        Check the explicit minimum gain rule.

        Returns
        -------
        bool
            True only when the signed PV gain exceeds the stated minimum.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export hold-versus-tender economics as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with position, date, exchange type, currency and exact
            decimal strings for all money fields. The uncapped ratio is
            nullable and ``clears_hurdle`` records the strict comparison.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export hold-versus-tender economics as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            One row with position, date, exchange type, currency and exact
            decimal strings for all money fields. The uncapped ratio is
            nullable and ``clears_hurdle`` records the strict comparison.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export hold-versus-tender economics as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row with position, date, exchange type, currency and exact
            decimal strings for all money fields. The uncapped ratio is
            nullable and ``clears_hurdle`` records the strict comparison.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export hold-versus-tender economics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row with position, date, exchange type, currency and exact
            decimal strings for all money fields. The uncapped ratio is
            nullable and ``clears_hurdle`` records the strict comparison.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> ExchangeOfferAnalysis:
        """
        Deserialize a ``ExchangeOfferAnalysis`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        ExchangeOfferAnalysis
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``ExchangeOfferAnalysis`` JSON.

        Examples
        --------
        >>> from datetime import date
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.models.credit import liability_management as lm
        >>> offer = lm.ExchangeOffer(
        ...     position_id="loan-42",
        ...     valuation_date=date(2026, 3, 31),
        ...     exchange_type="discount",
        ...     holdout_pv=Money(60, "USD"),
        ...     replacement_claims_pv=Money(75, "USD"),
        ...     tender_cash_pv=Money(2, "USD"),
        ...     equity_pv=Money(3, "USD"),
        ...     minimum_gain=Money(20, "USD"),
        ... )
        >>> result = lm.analyze_exchange_offer(offer)
        >>> lm.ExchangeOfferAnalysis.from_json(result.to_json()) == result
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

class LeverageImpact(_FactoryOnly):
    """
    Gross-leverage impact of a liability management exercise.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> from finstack_quant.core.money import Money
    >>> impact = liability_management.analyze_lme(
    ...     liability_management.LmeTerms(
    ...         lme_type="open_market_repurchase",
    ...         notional=Money(100, "USD"),
    ...         purchase_price_fraction="0.70",
    ...         participation_fraction="0.50",
    ...         gross_debt=Money(100, "USD"),
    ...         ebitda=Money(20, "USD"),
    ...     )
    ... ).leverage_impact
    >>> (impact.pre_leverage, impact.post_leverage)
    (5.0, 2.5)

    """

    @property
    def pre_total_debt(self) -> Money:
        """
        Return gross debt of the target instrument before the exercise.

        Returns
        -------
        Money
            Outstanding face amount, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def post_total_debt(self) -> Money:
        """
        Return gross debt of the target instrument after the exercise.

        Returns
        -------
        Money
            Face amount remaining once retired par is removed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pre_leverage(self) -> float:
        """
        Return gross debt over EBITDA before the exercise.

        Returns
        -------
        float
            Leverage as a multiple, so ``8.0`` reads as 8.0x.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def post_leverage(self) -> float:
        """
        Return gross debt over EBITDA after the exercise.

        Returns
        -------
        float
            Leverage as a multiple, so ``4.8`` reads as 4.8x.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def leverage_reduction(self) -> float:
        """
        Return the turns of leverage removed by the exercise.

        Returns
        -------
        float
            Retired principal divided directly by positive issuer EBITDA.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LeverageImpact:
        """
        Deserialize a ``LeverageImpact`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LeverageImpact
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LeverageImpact`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> from finstack_quant.core.money import Money
        >>> value = liability_management.analyze_lme(
        ...     liability_management.LmeTerms(
        ...         lme_type="tender_offer",
        ...         notional=Money(100, "USD"),
        ...         purchase_price_fraction="0.8",
        ...         participation_fraction="1.0",
        ...         gross_debt=Money(100, "USD"),
        ...         ebitda=Money(20, "USD"),
        ...     )
        ... ).leverage_impact
        >>> liability_management.LeverageImpact.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export leverage impact as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``currency``, ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export leverage impact as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``currency``, ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export leverage impact as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``currency``, ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export leverage impact as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``currency``, ``pre_total_debt``, ``post_total_debt``,
            ``pre_leverage``, ``post_leverage``, and ``leverage_reduction``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class LmeAnalysis(_FactoryOnly):
    """
    Issuer-side economics of a liability management exercise.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> from finstack_quant.core.money import Money
    >>> analysis = liability_management.analyze_lme(
    ...     liability_management.LmeTerms(
    ...         lme_type="open_market_repurchase",
    ...         notional=Money(100, "USD"),
    ...         purchase_price_fraction="0.70",
    ...         participation_fraction="0.50",
    ...     )
    ... )
    >>> analysis.notional_reduction == Money(50, "USD") and analysis.discount_capture == Money(15, "USD")
    True

    """

    @property
    def lme_type(self) -> str:
        """
        Return the canonical LME structure for this analysis.

        Returns
        -------
        str
            One of ``open_market_repurchase``, ``tender_offer``,
            ``amend_and_extend``, ``dropdown``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def terms(self) -> LmeTerms:
        """
        Inspect the transaction used to compute this result.

        Returns
        -------
        LmeTerms
            Validated issuer terms including the reporting basis.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def participating_par(self) -> Money:
        """
        Read the par participating in the transaction.

        Returns
        -------
        Money
            Exact accepted or amended amount, zero for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def remaining_target_par(self) -> Money | None:
        """
        Read the target principal still outstanding.

        Returns
        -------
        Money | None
            Target less retired par in the input currency, unavailable for a dropdown.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...
    @property
    def cost(self) -> Money:
        """
        Return the cash paid by the issuer.

        Returns
        -------
        Money
            Repurchase consideration or consent fees, in the input unit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def notional_reduction(self) -> Money:
        """
        Return the face amount retired by the exercise.

        Returns
        -------
        Money
            Par extinguished; zero for amend-and-extend and dropdowns.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def discount_capture(self) -> Money | None:
        """
        Read the signed purchase discount in the transaction currency.

        Returns
        -------
        Money | None
            Retired par less cash consideration for purchases, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...

    @property
    def discount_capture_fraction(self) -> str | None:
        """
        Return the discount captured as a fraction of par retired.

        Returns
        -------
        str | None
            One minus the purchase price fraction. Negative for a premium
            and unavailable when no par is retired.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def transfer_fraction(self) -> str | None:
        """
        Return the share transferred from the named asset basis.

        Returns
        -------
        str | None
            Decimal string in [0, 1] for a dropdown, otherwise None.

        Notes
        -----
        Reading the stored field does not raise.
        """
        ...

    @property
    def leverage_impact(self) -> LeverageImpact | None:
        """
        Return the gross-leverage block, when EBITDA was supplied.

        Returns
        -------
        LeverageImpact or None
            None when no positive EBITDA was provided.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export issuer-side LME economics as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``lme_type``, ``currency``, ``cost``,
            ``participating_par``, ``remaining_target_par``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``transfer_fraction``,
            ``pre_total_debt``, ``post_total_debt``, ``pre_leverage``, ``post_leverage``,
            and ``leverage_reduction`` (null when leverage is omitted).

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export issuer-side LME economics as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``lme_type``, ``currency``, ``cost``,
            ``participating_par``, ``remaining_target_par``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``transfer_fraction``,
            and flattened nullable leverage columns.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export issuer-side LME economics as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``lme_type``, ``currency``, ``cost``,
            ``participating_par``, ``remaining_target_par``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``transfer_fraction``,
            and flattened nullable leverage columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export issuer-side LME economics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``lme_type``, ``currency``, ``cost``,
            ``participating_par``, ``remaining_target_par``, ``notional_reduction``,
            ``discount_capture``, ``discount_capture_fraction``, ``transfer_fraction``,
            and flattened nullable leverage columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> LmeAnalysis:
        """
        Deserialize a ``LmeAnalysis`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        LmeAnalysis
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``LmeAnalysis`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import liability_management
        >>> from finstack_quant.core.money import Money
        >>> value = liability_management.analyze_lme(
        ...     liability_management.LmeTerms(
        ...         lme_type="tender_offer",
        ...         notional=Money(100, "USD"),
        ...         purchase_price_fraction="0.8",
        ...         participation_fraction="1.0",
        ...     )
        ... )
        >>> liability_management.LmeAnalysis.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

def analyze_exchange_offer(offer: ExchangeOffer | dict[str, Any]) -> ExchangeOfferAnalysis:
    """
    Compare present values for a resolved holder position.

    Parameters
    ----------
    offer : ExchangeOffer or dict
        Dated, same-currency offer or its canonical dictionary. On the wire,
        dates use ISO format and Money amounts use exact decimal strings.

    Returns
    -------
    ExchangeOfferAnalysis
        Tender PV, signed gain, break-even holdout PV, optional uncapped
        ratio to old par and the strict gain-above-hurdle test.

    Raises
    ------
    ValueError
        For missing or unknown fields, invalid values, currency mismatches
        or results outside exact decimal precision.

    Examples
    --------
    >>> from datetime import date
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.models.credit import liability_management as lm
    >>> offer = lm.ExchangeOffer(
    ...     position_id="loan-42",
    ...     valuation_date=date(2026, 3, 31),
    ...     exchange_type="discount",
    ...     holdout_pv=Money(60, "USD"),
    ...     replacement_claims_pv=Money(75, "USD"),
    ...     tender_cash_pv=Money(2, "USD"),
    ...     equity_pv=Money(3, "USD"),
    ...     minimum_gain=Money(20, "USD"),
    ... )
    >>> comparison = lm.analyze_exchange_offer(offer)
    >>> (comparison.pv_gain.amount, comparison.clears_hurdle)
    (20.0, False)
    """
    ...

def analyze_lme(terms: LmeTerms | dict[str, Any]) -> LmeAnalysis:
    """
    Compute discount capture and leverage impact for an LME transaction.

    Parameters
    ----------
    terms : LmeTerms or dict
        Validated issuer terms or a dictionary with the same transaction
        tag and fields. Use decimal strings for participation, cash
        price, extension fee and asset transfer.

    Returns
    -------
    LmeAnalysis
        Cash cost, par retired, signed discount and optional gross issuer
        leverage. The discount fraction is unavailable without retirement.

    Raises
    ------
    ValueError
        If the tagged fields are missing, unknown, invalid for the
        selected transaction or produce unrepresentable amounts.

    Examples
    --------
    >>> from finstack_quant.models.credit import liability_management
    >>> from finstack_quant.core.money import Money
    >>> terms = liability_management.LmeTerms(
    ...     lme_type="open_market_repurchase",
    ...     notional=Money(100, "USD"),
    ...     purchase_price_fraction="0.70",
    ...     participation_fraction="0.50",
    ... )
    >>> liability_management.analyze_lme(terms).discount_capture == Money(15, "USD")
    True

    """
    ...
