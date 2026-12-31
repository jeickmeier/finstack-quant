"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/credit/rating.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.types import CreditRating
import datetime
import numpy as np
from numpy.typing import NDArray
import pandas
import polars as pl
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import HazardCurve
from finstack_quant.core.table import ArrowTable, LabeledSeries
from typing import Any

class RatingFactorTable(_FactoryOnly):
    """
    Ordered rating factors supplied by the caller with dated provenance.

    Examples
    --------
    >>> from finstack_quant.models.credit import RatingFactorTable
    >>> table = RatingFactorTable.from_json(
    ...     '{"snapshot":{"id":"demo","version":"1","source":"Illustrative","effective_date":"2026-11-11","applicability":"Corporate"},"methodology":"Illustrative","units":"dimensionless","rows":[{"source_symbol":"B2","rating":"B","factor":2720}]}'
    ... )
    >>> (table.get_factor("B"), table.snapshot_id)
    (2720.0, 'demo')

    """

    def rating_from_warf(self, warf: float) -> str:
        """
        Select the nearest distinct factor and return its unique canonical grade.

        Parameters
        ----------
        warf : float
            Finite dimensionless weighted average inside the observed range.

        Returns
        -------
        str
            Canonical rating symbol. Exact midpoints select the larger factor.

        Raises
        ------
        ValueError
            If the input is outside the table range or the nearest factor is ambiguous.
        """
        ...

    def get_factor(self, rating: str | CreditRating) -> float:
        """
        Rating factor for an exact rating notch.

        Parameters
        ----------
        rating : str | CreditRating
            Rating notch as a ``core.types.CreditRating`` or a rating string
            (``"BBB-"``, ``"Baa3"``).

        Returns
        -------
        float
            Rating factor.

        Raises
        ------
        ValueError
            If the rating string cannot be parsed.
        KeyError
            If this table has no factor for the rating.
        TypeError
            If ``rating`` is neither a string nor a ``CreditRating``.
        """
        ...

    @property
    def snapshot_id(self) -> str:
        """
        Normalized identifier of the selected dated table.

        Returns
        -------
        str
            Normalized identifier of the selected dated table.

        Notes
        -----
        Reading this field does not raise.
        """
        ...

    @property
    def methodology(self) -> str:
        """
        Methodology label supplied with this dated table.

        Returns
        -------
        str
            Methodology label.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RatingFactorTable:
        """
        Validate a dated snapshot, methodology, dimensionless units and ordered factor rows.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        RatingFactorTable
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``RatingFactorTable`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import RatingFactorTable
        >>> value = RatingFactorTable.from_json(
        ...     '{"snapshot":{"id":"demo","version":"1","source":"Illustrative","effective_date":"2026-11-11","applicability":"Corporate"},"methodology":"Illustrative","units":"dimensionless","rows":[{"source_symbol":"B2","rating":"B","factor":2720}]}'
        ... )
        >>> RatingFactorTable.from_json(value.to_json()).to_json() == value.to_json()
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
