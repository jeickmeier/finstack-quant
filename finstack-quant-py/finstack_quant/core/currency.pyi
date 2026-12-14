"""
ISO-4217 currency bindings from ``finstack-quant-core``.

Provides the :class:`Currency` type for representing ISO-4217 currencies with
numeric codes and minor-unit precision. Module-level constants are provided for
every supported currency (e.g. ``USD``, ``EUR``, ``GBP``).

Example::

    >>> from finstack_quant.core.currency import Currency, USD
    >>> usd = Currency("USD")
    >>> str(usd)
    'USD'
    >>> usd.numeric
    840
    >>> usd == USD
    True

Examples
--------
>>> from finstack_quant.core.currency import Currency
>>> str(Currency.from_numeric(840))
'USD'

"""

from __future__ import annotations

__all__ = [
    "Currency",
    "AED",
    "AFN",
    "ALL",
    "AMD",
    "ANG",
    "AOA",
    "ARS",
    "AUD",
    "AWG",
    "AZN",
    "BAM",
    "BBD",
    "BDT",
    "BGN",
    "BHD",
    "BIF",
    "BMD",
    "BND",
    "BOB",
    "BRL",
    "BSD",
    "BTN",
    "BWP",
    "BYN",
    "BZD",
    "CAD",
    "CDF",
    "CHF",
    "CLF",
    "CLP",
    "CNY",
    "COP",
    "CRC",
    "CUC",
    "CUP",
    "CVE",
    "CZK",
    "DJF",
    "DKK",
    "DOP",
    "DZD",
    "EGP",
    "ERN",
    "ETB",
    "EUR",
    "FJD",
    "FKP",
    "GBP",
    "GEL",
    "GHS",
    "GIP",
    "GMD",
    "GNF",
    "GTQ",
    "GYD",
    "HKD",
    "HNL",
    "HRK",
    "HTG",
    "HUF",
    "IDR",
    "ILS",
    "INR",
    "IQD",
    "IRR",
    "ISK",
    "JMD",
    "JOD",
    "JPY",
    "KES",
    "KGS",
    "KHR",
    "KMF",
    "KPW",
    "KRW",
    "KWD",
    "KYD",
    "KZT",
    "LAK",
    "LBP",
    "LKR",
    "LRD",
    "LSL",
    "LYD",
    "MAD",
    "MDL",
    "MGA",
    "MKD",
    "MMK",
    "MNT",
    "MOP",
    "MRU",
    "MUR",
    "MVR",
    "MWK",
    "MXN",
    "MYR",
    "MZN",
    "NAD",
    "NGN",
    "NIO",
    "NOK",
    "NPR",
    "NZD",
    "OMR",
    "PAB",
    "PEN",
    "PGK",
    "PHP",
    "PKR",
    "PLN",
    "PYG",
    "QAR",
    "RON",
    "RSD",
    "RUB",
    "RWF",
    "SAR",
    "SBD",
    "SCR",
    "SDG",
    "SEK",
    "SGD",
    "SHP",
    "SLE",
    "SLL",
    "SOS",
    "SRD",
    "SSP",
    "STN",
    "SYP",
    "SZL",
    "THB",
    "TJS",
    "TMT",
    "TND",
    "TOP",
    "TRY",
    "TTD",
    "TWD",
    "TZS",
    "UAH",
    "UGX",
    "USD",
    "UYU",
    "UZS",
    "VED",
    "VES",
    "VND",
    "VUV",
    "WST",
    "XAF",
    "XCD",
    "XCG",
    "XOF",
    "XPF",
    "YER",
    "ZAR",
    "ZMW",
    "ZWG",
    "ZWL",
]

class Currency:
    """
    ISO 4217 currency identified by its alphabetic code.

    Immutable, hashable value type representing a single ISO-4217 currency.
    Supports comparison with other ``Currency`` instances. Parse ISO code
    strings explicitly before comparison.

    Parameters
    ----------
    code : str
        Three-letter ISO-4217 alphabetic code (case-insensitive).

    Raises
    ------
    ValueError
        If *code* is not a recognised ISO-4217 currency.

    Examples
    --------
    >>> from finstack_quant.core.currency import Currency
    >>> eur = Currency("EUR")
    >>> str(eur)
    'EUR'
    >>> eur.numeric
    978
    >>> eur.decimals
    2
    >>> eur == Currency("EUR")
    True
    """

    def __init__(self, code: str) -> None:
        """
        Parse an ISO-4217 alphabetic code (case-insensitive).

        Parameters
        ----------
        code : str
            Three-letter ISO-4217 alphabetic code; case-insensitive, and
            surrounding whitespace is not trimmed (``" USD "`` is rejected).

        Raises
        ------
        ValueError
            If *code* is not a recognised currency. The message is the Rust
            parser's, ``Invalid currency code "<code>": not a supported
            ISO-4217 alphabetic code``, identical in WASM.
        """
        ...

    @classmethod
    def from_numeric(cls, code: int) -> Currency:
        """
        Construct from an ISO-4217 numeric code with a unique supported match.

        Numeric codes are metadata, not identities: distinct supported
        currencies may share one, and such a code is ambiguous.

        Parameters
        ----------
        code : int
            ISO-4217 numeric code (e.g. ``840`` for USD).

        Returns
        -------
        Currency
            The only supported currency with that numeric code.

        Raises
        ------
        TypeError
            If *code* is boolean or lacks a valid integer index.
        ValueError
            If no supported currency has *code* (the message names it), or
            several do (the message names each alphabetic code).

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> str(Currency.from_numeric(840))
        'USD'

        """
        ...

    @property
    def numeric(self) -> int:
        """
        ISO-4217 numeric code metadata.

        The alphabetic code is the currency identity; equality, hashing and
        ordering follow it, and distinct currencies may share a numeric code.

        Returns
        -------
        int
            ISO-4217 numeric code, such as ``840`` for USD.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def decimals(self) -> int:
        """
        Typical number of decimal places (minor units) for this currency.

        Returns
        -------
        int
            Typical number of decimal places (minor units) for this currency.

        Notes
        -----
        This accessor does not raise; it returns the ISO 4217 minor-unit count
        from the generated table. A missing table entry falls back to 2 decimal
        places.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this currency to a JSON string.

        Returns
        -------
        str
            JSON representation.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> Currency:
        """
        Deserialize a currency from a JSON string.

        Parameters
        ----------
        json : str
            JSON payload.

        Returns
        -------
        Currency
            The deserialized currency.

        Raises
        ------
        ValueError
            If *json* is not valid or does not represent a known currency.

        Examples
        --------
        >>> from finstack_quant.core.currency import Currency
        >>> str(Currency.from_json(Currency.from_numeric(840).to_json()))
        'USD'

        """
        ...

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __ne__(self, other: object) -> bool: ...
    def __lt__(self, other: object) -> bool: ...
    def __le__(self, other: object) -> bool: ...
    def __gt__(self, other: object) -> bool: ...
    def __ge__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

# Module-level currency constants for every supported ISO-4217 currency.
AED: Currency
AFN: Currency
ALL: Currency
AMD: Currency
ANG: Currency
AOA: Currency
ARS: Currency
AUD: Currency
AWG: Currency
AZN: Currency
BAM: Currency
BBD: Currency
BDT: Currency
BGN: Currency
BHD: Currency
BIF: Currency
BMD: Currency
BND: Currency
BOB: Currency
BRL: Currency
BSD: Currency
BTN: Currency
BWP: Currency
BYN: Currency
BZD: Currency
CAD: Currency
CDF: Currency
CHF: Currency
CLF: Currency
CLP: Currency
CNY: Currency
COP: Currency
CRC: Currency
CUC: Currency
CUP: Currency
CVE: Currency
CZK: Currency
DJF: Currency
DKK: Currency
DOP: Currency
DZD: Currency
EGP: Currency
ERN: Currency
ETB: Currency
EUR: Currency
FJD: Currency
FKP: Currency
GBP: Currency
GEL: Currency
GHS: Currency
GIP: Currency
GMD: Currency
GNF: Currency
GTQ: Currency
GYD: Currency
HKD: Currency
HNL: Currency
HRK: Currency
HTG: Currency
HUF: Currency
IDR: Currency
ILS: Currency
INR: Currency
IQD: Currency
IRR: Currency
ISK: Currency
JMD: Currency
JOD: Currency
JPY: Currency
KES: Currency
KGS: Currency
KHR: Currency
KMF: Currency
KPW: Currency
KRW: Currency
KWD: Currency
KYD: Currency
KZT: Currency
LAK: Currency
LBP: Currency
LKR: Currency
LRD: Currency
LSL: Currency
LYD: Currency
MAD: Currency
MDL: Currency
MGA: Currency
MKD: Currency
MMK: Currency
MNT: Currency
MOP: Currency
MRU: Currency
MUR: Currency
MVR: Currency
MWK: Currency
MXN: Currency
MYR: Currency
MZN: Currency
NAD: Currency
NGN: Currency
NIO: Currency
NOK: Currency
NPR: Currency
NZD: Currency
OMR: Currency
PAB: Currency
PEN: Currency
PGK: Currency
PHP: Currency
PKR: Currency
PLN: Currency
PYG: Currency
QAR: Currency
RON: Currency
RSD: Currency
RUB: Currency
RWF: Currency
SAR: Currency
SBD: Currency
SCR: Currency
SDG: Currency
SEK: Currency
SGD: Currency
SHP: Currency
SLE: Currency
SLL: Currency
SOS: Currency
SRD: Currency
SSP: Currency
STN: Currency
SYP: Currency
SZL: Currency
THB: Currency
TJS: Currency
TMT: Currency
TND: Currency
TOP: Currency
TRY: Currency
TTD: Currency
TWD: Currency
TZS: Currency
UAH: Currency
UGX: Currency
USD: Currency
UYU: Currency
UZS: Currency
VED: Currency
VES: Currency
VND: Currency
VUV: Currency
WST: Currency
XAF: Currency
XCD: Currency
XCG: Currency
XOF: Currency
XPF: Currency
YER: Currency
ZAR: Currency
ZMW: Currency
ZWG: Currency
ZWL: Currency
