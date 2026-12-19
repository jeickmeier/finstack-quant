"""Tests for the Python JSON-text guard: a ``str`` is a value, and text leaves through ``to_json``."""

from __future__ import annotations

import ast
import importlib.util
from pathlib import Path
import sys

import pytest

_SCRIPT_PATH = Path(__file__).parents[1] / "checks" / "check_python_input_forms.py"
_SPEC = importlib.util.spec_from_file_location("check_python_input_forms", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)

_CLASSES = """class Spec:
    @classmethod
    def from_json(cls, text: str) -> Spec: ...

class Book:
    @staticmethod
    def from_spec(spec: str) -> Book: ...

class Params:
    def __init__(self, rate: float) -> None: ...

class Kind:
    @classmethod
    def from_name(cls, name: str) -> Kind: ...
"""


def _stubs(tmp_path: Path, functions: str) -> Path:
    root = tmp_path / "pkg"
    root.mkdir()
    (root / "types.pyi").write_text(_CLASSES, encoding="utf-8")
    (root / "api.pyi").write_text(functions, encoding="utf-8")
    return root


def _exempt_nothing(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(_MODULE, "LABEL_CLASSES", {})
    monkeypatch.setattr(_MODULE, "JSON_NAMED", {})
    monkeypatch.setattr(_MODULE, "UNTYPED_DICTS", {})
    monkeypatch.setattr(_MODULE, "HAND_WRITTEN_TYPED_DICTS", {})


def _reported(diagnostics: list[str]) -> list[str]:
    return [line.split(": ", 1)[1].split(" takes ")[0] for line in diagnostics]


def test_str_beside_a_package_class_is_reported(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Every union form is read: ``|``, ``Optional``, ``Union``, nested and quoted."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from typing import Any, Optional, Sequence, Union

def bar_union(spec: Spec | str) -> None: ...
def optional(spec: Optional[Spec | str] = None) -> None: ...
def typing_union(book: Union[Book, str, None]) -> None: ...
def nested(specs: Sequence[Spec | str]) -> None: ...
def quoted(spec: "Spec | str") -> None: ...
def no_loader(params: Params | dict[str, Any] | str) -> None: ...

class Runner:
    def run(self, *, spec: str | Spec) -> None: ...
""",
    )

    diagnostics = _MODULE.check(root)

    assert _reported(diagnostics) == [
        "bar_union(spec)",
        "optional(spec)",
        "typing_union(book)",
        "nested(specs)",
        "quoted(spec)",
        "no_loader(params)",
        "Runner.run(spec)",
    ]
    assert "takes `str` beside Spec;" in diagnostics[0]
    assert "takes `str` beside Book;" in diagnostics[2]
    assert "takes `str` beside Params;" in diagnostics[5]


def test_type_aliases_are_expanded(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A class hidden behind a module-level alias is still seen, in every alias spelling."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from typing import Any, TypeAlias

_Input = dict[str, Any] | Spec | Book
_Annotated: TypeAlias = Params | None
type _Modern = Kind | int
_Outer = _Input | float
_Loop = _Loop | str

def plain(value: _Input | str) -> None: ...
def annotated(value: _Annotated | str) -> None: ...
def modern(value: _Modern | str) -> None: ...
def chained(value: list[_Outer | str]) -> None: ...
def alone(value: _Input) -> None: ...
def looped(value: _Loop) -> None: ...
""",
    )

    diagnostics = _MODULE.check(root)

    assert _reported(diagnostics) == ["plain(value)", "annotated(value)", "modern(value)", "chained(value)"]
    assert "takes `str` beside Book, Spec;" in diagnostics[0]
    assert "takes `str` beside Params;" in diagnostics[1]
    assert "takes `str` beside Kind;" in diagnostics[2]


def test_values_and_separate_unions_are_not_reported(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A label, a builtin beside ``str``, and ``str`` in a different union are fine."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """import datetime
from typing import Any

def label(name: str, code: str | None = None) -> None: ...
def typed(spec: Spec, book: Book | None = None) -> None: ...
def builtins(as_of: datetime.date | str, value: float | int | str) -> None: ...
def mapping(payload: dict[str, Any] | str) -> None: ...
def separate(specs: dict[str, Spec], tags: list[str] | None = None) -> None: ...
def returns_text(spec: Spec) -> Spec | str: ...
""",
    )

    assert _MODULE.check(root) == []


def test_exemptions_apply_and_stale_ones_are_errors(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A label class is exempt; an unused entry is reported."""
    root = _stubs(
        tmp_path,
        """def label(kind: Kind | str) -> None: ...
def mixed(value: Kind | Spec | str) -> None: ...
""",
    )
    _exempt_nothing(monkeypatch)
    monkeypatch.setattr(_MODULE, "LABEL_CLASSES", {"Kind": "a variant name"})
    diagnostics = _MODULE.check(root)
    assert _reported(diagnostics) == ["mixed(value)"]
    assert "takes `str` beside Spec;" in diagnostics[0]

    monkeypatch.setattr(_MODULE, "LABEL_CLASSES", {"Kind": "a variant name", "Spec": "exempt here", "Gone": "unused"})
    assert _MODULE.check(root) == [
        "LABEL_CLASSES entry 'Gone' matches no parameter; remove it",
    ]


def test_a_public_name_ending_in_json_is_reported(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Functions, methods, properties and attributes are read; the two JSON forms and private names are not."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """def events_json(book: Book) -> str: ...
def _private_json(book: Book) -> str: ...
def jsonify(book: Book) -> str: ...

class Report:
    data_json: str
    def to_json(self) -> str: ...
    @classmethod
    def from_json(cls, text: str) -> Report: ...
    def rows_json(self) -> str: ...
    @property
    def market_json(self) -> str: ...
    def data(self) -> dict[str, float]: ...

    class Inner:
        def row_json(self, index: int) -> str: ...

class _Hidden:
    def rows_json(self) -> str: ...
""",
    )

    diagnostics = _MODULE.check(root)

    assert [line.split(": ", 1)[1].split(" is named ")[0] for line in diagnostics] == [
        "events_json",
        "Report.data_json",
        "Report.rows_json",
        "Report.market_json",
        "Report.Inner.row_json",
    ]
    assert diagnostics[0].endswith("or list it in JSON_NAMED with its reason")


def test_listed_json_names_pass_and_stale_ones_are_errors(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A listed name is exempt in its own stub only; an entry that matches nothing is reported."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """def validate_spec_json(text: str) -> str: ...

class Report:
    def rows_json(self) -> str: ...
""",
    )
    monkeypatch.setattr(
        _MODULE,
        "JSON_NAMED",
        {("api.pyi", "validate_spec_json"): "validates JSON text", ("api.pyi", "Report.rows_json"): "no typed member"},
    )
    assert _MODULE.check(root) == []

    monkeypatch.setattr(
        _MODULE,
        "JSON_NAMED",
        {
            ("api.pyi", "validate_spec_json"): "validates JSON text",
            ("types.pyi", "Report.rows_json"): "listed under the wrong stub",
        },
    )
    diagnostics = _MODULE.check(root)
    assert len(diagnostics) == 2
    assert "Report.rows_json is named `*_json`" in diagnostics[0]
    assert diagnostics[1] == "JSON_NAMED entry ('types.pyi', 'Report.rows_json') matches no function; remove it"


def test_a_dict_of_unnamed_shape_is_reported(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Every spelling is read; a named shape, a dict beside another type and a private owner are not."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from collections.abc import Mapping
from typing import Any

_Payload = dict[str, Any]

def plain(spec: dict[str, Any]) -> None: ...
def optional(config: dict[str, object] | None = None) -> None: ...
def mapping(options: Mapping[str, Any]) -> None: ...
def aliased(payload: _Payload) -> None: ...
def named(weights: dict[str, float], rows: list[dict[str, Any]]) -> dict[str, Any]: ...
def beside(spec: Spec | dict[str, Any]) -> None: ...
def _private(spec: dict[str, Any]) -> None: ...

class Runner:
    def __init__(self, settings: dict[str, Any]) -> None: ...
    def run(self, *, grid: Mapping[str, object] | None = None) -> None: ...
    def _helper(self, spec: dict[str, Any]) -> None: ...

class _Hidden:
    def run(self, spec: dict[str, Any]) -> None: ...
""",
    )

    diagnostics = _MODULE.check(root)

    assert [line.split(": ", 1)[1].split(" is a dict ")[0] for line in diagnostics] == [
        "plain(spec)",
        "optional(config)",
        "mapping(options)",
        "aliased(payload)",
        "Runner.__init__(settings)",
        "Runner.run(grid)",
    ]
    assert diagnostics[0].endswith("or list it in UNTYPED_DICTS with its reason")


def test_listed_dicts_pass_and_stale_ones_are_errors(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """A listed parameter is exempt in its own stub only; an entry that matches nothing is reported."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from typing import Any

def tag(meta: dict[str, Any]) -> None: ...
def price(spec: dict[str, Any]) -> None: ...
""",
    )
    monkeypatch.setattr(_MODULE, "UNTYPED_DICTS", {("api.pyi", "tag", "meta"): "free-form user data"})
    diagnostics = _MODULE.check(root)
    assert len(diagnostics) == 1
    assert "price(spec) is a dict of unnamed shape" in diagnostics[0]

    monkeypatch.setattr(
        _MODULE,
        "UNTYPED_DICTS",
        {
            ("api.pyi", "tag", "meta"): "free-form user data",
            ("api.pyi", "price", "spec"): "listed for the test",
            ("types.pyi", "tag", "meta"): "listed under the wrong stub",
        },
    )
    assert _MODULE.check(root) == ["UNTYPED_DICTS entry ('types.pyi', 'tag', 'meta') matches no parameter; remove it"]


def test_a_hand_written_typed_dict_is_reported(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """Both declaration forms are read, private names included; a listed one passes and a stale entry fails."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from typing import TypedDict

class Row(TypedDict):
    value: float

class _Options(TypedDict, total=False):
    rate: float

class Wide(Row):
    label: str

Pair = TypedDict("Pair", {"left": float, "right": float})

class Plain:
    value: float
""",
    )

    diagnostics = _MODULE.check(root)

    names = [line.split(": ", 1)[1].split(" is a hand-written ")[0] for line in diagnostics]
    assert names == ["Row", "_Options", "Wide", "Pair"]
    assert diagnostics[0].endswith("or list it in HAND_WRITTEN_TYPED_DICTS with its reason")

    monkeypatch.setattr(
        _MODULE,
        "HAND_WRITTEN_TYPED_DICTS",
        {
            ("api.pyi", "Row"): "the shape of a returned row",
            ("api.pyi", "_Options"): "the shape of a returned row",
            ("api.pyi", "Wide"): "the shape of a returned row",
            ("api.pyi", "Pair"): "the shape of a returned row",
            ("api.pyi", "Gone"): "unused",
        },
    )
    assert _MODULE.check(root) == ["HAND_WRITTEN_TYPED_DICTS entry ('api.pyi', 'Gone') matches no TypedDict; remove it"]


def test_main_reports_and_sets_the_exit_code(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """The command prints each finding to stderr and exits 1; a clean tree exits 0."""
    _exempt_nothing(monkeypatch)
    root = _stubs(tmp_path, "def run(spec: Spec | str) -> None: ...\n")

    assert _MODULE.main(["--stub-root", str(root)]) == 1
    assert "run(spec) takes `str` beside Spec;" in capsys.readouterr().err

    (root / "api.pyi").write_text("def run(spec: Spec) -> None: ...\n", encoding="utf-8")
    assert _MODULE.main(["--stub-root", str(root)]) == 0
    assert "clean (2 stub files)" in capsys.readouterr().out


def test_the_repository_stubs_are_clean() -> None:
    """The checked-in stubs pass, and every exemption in the script is still used."""
    assert _MODULE.check(_MODULE.STUB_ROOT) == []


def test_typed_dict_inheritance_matches_ast_walk_bfs_across_try_and_match(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """``except``/``except*`` and ``match`` bodies sit one BFS level deeper, matching ``ast.walk``."""
    _exempt_nothing(monkeypatch)
    root = _stubs(
        tmp_path,
        """from typing import TypedDict

try:
    pass
except Exception:
    class ChildInExcept(BaseInElse):
        y: int
else:
    class BaseInElse(TypedDict):
        x: int

try:
    pass
except* ValueError:
    class ChildInExceptStar(BaseInStarElse):
        b: int
else:
    class BaseInStarElse(TypedDict):
        a: int

match 1:
    case 1:
        class ChildInMatch(BaseInIf):
            z: int

if True:
    class BaseInIf(TypedDict):
        w: int
""",
    )

    diagnostics = _MODULE.check(root)

    names = [line.split(": ", 1)[1].split(" is a hand-written ")[0] for line in diagnostics]
    assert names == [
        "BaseInElse",
        "BaseInStarElse",
        "BaseInIf",
        "ChildInExcept",
        "ChildInExceptStar",
        "ChildInMatch",
    ]


def test_iter_statements_matches_ast_walk_order_for_all_compound_statements() -> None:
    """``_iter_statements`` yields every ``ast.stmt`` in exact ``ast.walk`` BFS order."""
    source = """
if a:
    s_if_1 = 1
else:
    s_if_2 = 2
for x in y:
    s_for_1 = 1
else:
    s_for_2 = 2
async def af():
    async for x in y:
        s_afor_1 = 1
    else:
        s_afor_2 = 2
    async with ctx:
        s_awith = 1
def f():
    while cond:
        s_while_1 = 1
    else:
        s_while_2 = 2
    with ctx:
        s_with = 1
class C:
    s_cls = 1
try:
    s_try_body = 1
except ValueError:
    s_try_exc_1 = 1
except KeyError:
    s_try_exc_2 = 2
else:
    s_try_else = 1
finally:
    s_try_fin = 1
try:
    s_tstar_body = 1
except* ValueError:
    s_tstar_exc = 1
else:
    s_tstar_else = 1
finally:
    s_tstar_fin = 1
match v:
    case 1:
        s_match_1 = 1
    case _:
        s_match_2 = 2
"""
    tree = ast.parse(source)
    expected = [node for node in ast.walk(tree) if isinstance(node, ast.stmt)]
    actual = list(_MODULE._iter_statements(tree))
    assert actual == expected
