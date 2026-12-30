"""Separate historical trends and measure variation by frequency.

>>> from finstack_quant import econ
>>> econ.hp({"y": [1.0, 2.0, 3.0], "lambda": 0.0, "iterations": 1})["periods"]
[0, 1, 2]
"""

from finstack_quant._wire.econ import HpFit, HpSpec, SpectrumFit, SpectrumSpec

def hp(spec: HpSpec) -> HpFit:
    """Separate a historical series into a Hodrick–Prescott trend and a cycle.

    Parameters
    ----------
    spec : HpSpec
        Supply at least three finite levels in y, optional consecutive increasing integer
        periods (default zero-based), finite nonnegative lambda in sampling-period units
        and positive integer iterations. One pass is ordinary HP. Further passes smooth
        the residual and add it to the trend. Zero penalty interpolates the data.

    Returns
    -------
    HpFit
        Trend and cycle in input units at every date, including endpoints, and the
        penalty and pass count. Both components use the whole sample, including later dates.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unserializable value.
    ValueError
        Periods have gaps, fewer than three finite levels are supplied, lambda is negative,
        iterations is zero or the requested passes exceed work limits.
    RuntimeError
        The filter cannot resolve a curvature pivot or a trend or cycle overflows.

    Sources
    -------
    - Hodrick and Prescott (1997). Postwar U.S. Business Cycles: An Empirical Investigation.
      https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation
    - Phillips and Shi (2019, revised 2020). Boosting: Why You Can Use the HP Filter.
      https://arxiv.org/abs/1905.00175

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.hp({"y": [1.0, 2.0, 10.0, 4.0, 5.0], "lambda": 1.0, "iterations": 1})
    >>> round(result["trend"][2], 6)
    5.916667
    """
    ...

def spectrum(spec: SpectrumSpec) -> SpectrumFit:
    """Estimate a one-sided periodogram, Welch average or smoothed cross spectrum.

    Parameters
    ----------
    spec : SpectrumSpec
        Supply at least three finite levels in y and optionally aligned other and consecutive
        increasing integer periods (default row order). Set demean to remove each segment
        mean and taper to the cosine fraction per end from 0 to 0.5. Choose segment_length
        from three to the sample size (default full sample), nonnegative overlap below this
        length and nonnegative Daniell half-width smooth in bins. The odd circular window
        must fit a segment. Zero overlap and smooth disable each operation.

    Returns
    -------
    SpectrumFit
        Frequencies in cycles per period, power in squared units per bin, segment counts
        and omitted tail length. With other as input X and y as response Y, includes
        Y times conjugate X, squared coherence, gain and phase in radians. Undefined
        ratios and angles are None at bins with insufficient power. With one unsmoothed
        segment, coherence is one wherever both powers are positive by construction.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unserializable value.
    ValueError
        Series or dates are misaligned, data are nonfinite, the taper or segment settings
        are invalid, the smoothing window is too wide or work exceeds limits.
    RuntimeError
        Spectral power or a cross product cannot be represented in the original units.

    Sources
    -------
    - Welch (1967). The use of fast Fourier transform for the estimation of power spectra: A
      method based on time averaging over short, modified periodograms.
      https://doi.org/10.1109/TAU.1967.1161901

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.spectrum({"y": [0.0, 1.0, 0.0, -1.0], "demean": True, "taper": 0.0, "overlap": 0, "smooth": 0})
    >>> result["frequency"]
    [0.0, 0.25, 0.5]
    """
    ...
