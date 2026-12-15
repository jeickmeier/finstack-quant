"""Finstack Quant: Python bindings for the Rust quantitative-finance toolkit.

The public API mirrors the Rust umbrella crate structure exactly.
Import subpackages by domain::

    from finstack_quant import calibration, core, analytics, valuations

The compiled extension loads on the first import of a compiled domain or access
to ``__version__``. The package root and ``finstack_quant.reporting`` can be
imported independently.

The installed version is available as ``finstack_quant.__version__`` — record it
alongside results so a notebook stays reproducible.

Examples:
>>> from finstack_quant import core
>>> core.dates.Tenor.parse("3M").months
3

"""

from collections.abc import Sequence
import importlib as _importlib
from importlib.abc import Loader as _Loader, MetaPathFinder as _MetaPathFinder
from importlib.machinery import ModuleSpec as _ModuleSpec
import sys as _sys
from types import ModuleType
from typing import TYPE_CHECKING

__all__ = [
    "__version__",
    "analytics",
    "attribution",
    "calibration",
    "cashflows",
    "core",
    "covenants",
    "curve_fit",
    "econ",
    "features",
    "margin",
    "models",
    "portfolio",
    "reporting",
    "scenarios",
    "schema",
    "statements",
    "statements_analytics",
    "valuations",
]

# Lazily importable domains. `__all__` also carries `__version__`, which is a
# plain attribute served by `__getattr__` rather than the package importer.
_SUBMODULES: frozenset[str] = frozenset(__all__) - {"__version__"}
_COMPILED_DOMAINS = _SUBMODULES - {"reporting"}


class _CompiledModuleLoader(_Loader):
    def exec_module(self, module: ModuleType) -> None:
        """Load the extension and publish its canonical module."""
        extension = _importlib.import_module(f"{__name__}.finstack_quant")
        path = module.__name__
        _sys.modules[path] = getattr(extension, path.rsplit(".", maxsplit=1)[1])


class _CompiledSubmoduleFinder(_MetaPathFinder):
    def find_spec(
        self,
        fullname: str,
        _path: Sequence[str] | None,
        target: ModuleType | None = None,
    ) -> _ModuleSpec | None:
        """Resolve a compiled domain or its registered descendants."""
        package, _, relative = fullname.partition(".")
        domain, descendant, _ = relative.partition(".")
        if package != __name__ or domain not in _COMPILED_DOMAINS:
            return None
        if target is not None:
            raise ImportError(f"cannot reload compiled module {fullname!r}", name=fullname)
        if (module := _sys.modules.get(fullname)) is not None:
            return module.__spec__
        if descendant:
            return None
        # Import the extension in the loader. Importing it here would register
        # the module before importlib has selected the loader.
        return _ModuleSpec(fullname, _CompiledModuleLoader(), is_package=True)


# Preserve the installed finder when the package module is reloaded.
if "_compiled_submodule_finder" not in globals():
    _compiled_submodule_finder = _CompiledSubmoduleFinder()
    _sys.meta_path.insert(0, _compiled_submodule_finder)

if TYPE_CHECKING:
    # Declared for type checkers and IDEs; resolved lazily via `__getattr__`.
    __version__: str

    from . import (
        analytics as analytics,
        attribution as attribution,
        calibration as calibration,
        cashflows as cashflows,
        core as core,
        covenants as covenants,
        curve_fit as curve_fit,
        econ as econ,
        features as features,
        margin as margin,
        models as models,
        portfolio as portfolio,
        reporting as reporting,
        scenarios as scenarios,
        schema as schema,
        statements as statements,
        statements_analytics as statements_analytics,
        valuations as valuations,
    )


def __getattr__(name: str) -> ModuleType | str:
    if name == "__version__":
        # Served lazily for the same reason the domains are: reading it must not
        # drag the compiled extension (and every domain's registration) into a
        # bare `import finstack_quant`.
        from finstack_quant.finstack_quant import __version__ as version

        globals()["__version__"] = version
        return version
    if name in _SUBMODULES:
        mod = _importlib.import_module(f".{name}", __name__)
        globals()[name] = mod
        return mod
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
