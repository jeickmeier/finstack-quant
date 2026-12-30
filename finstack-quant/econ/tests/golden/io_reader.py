"""Independent offline fixture writer using the Microsoft CFB and BIFF8 record layouts."""

from datetime import datetime
from pathlib import Path
import struct
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

import xlsxwriter

with ZipFile("io_reader.zip", "w") as z:
    for name, rows in (("2019.csv", "1,2\n"), ("2020.csv", "20,5,70,5\n20,0,10,20\n")):
        z.writestr(ZipInfo(name), rows, compress_type=ZIP_DEFLATED)

data = [[20, 5, 70, 5], [20, 0, 10, 20]]
with xlsxwriter.Workbook("io_reader.xlsx") as book:
    book.set_properties({"created": datetime(2020, 1, 1)})
    notes = book.add_worksheet("Notes")
    notes.write_row("C4", ["missing", 2])
    sheet = book.add_worksheet("Data")
    sheet.write_row("B3", data[0])
    sheet.write_row("B4", data[1])


def _rec(kind: int, payload: bytes = b"") -> bytes:
    return struct.pack("<HH", kind, len(payload)) + payload


def _bof(kind: int) -> bytes:
    return _rec(0x809, struct.pack("<HHHHII", 0x600, kind, 0xDBB, 1997, 0x41, 6))


def _sheet_record(rows: list[list[int]]) -> bytes:
    body = _bof(16) + _rec(0x200, struct.pack("<IIHHH", 2, 2 + len(rows), 1, 1 + len(rows[0]), 0))
    for r, row in enumerate(rows, 2):
        for c, x in enumerate(row, 1):
            body += _rec(0x203, struct.pack("<HHHd", r, c, 0, x))
    return body + _rec(10)


def _globals_record(offset: int) -> bytes:
    body = _bof(5) + _rec(0x42, struct.pack("<H", 1200))
    for name, block in [(b"Notes", notes_block), (b"Data", data_block)]:
        body += _rec(0x85, struct.pack("<IHBB", offset, 0, len(name), 0) + name)
        offset += len(block)
    return body + _rec(10)


notes_block = _sheet_record([[1, 2]])
data_block = _sheet_record(data)
workbook = (_globals_record(len(_globals_record(0))) + notes_block + data_block).ljust(4096, b"\0")
free, end, fat = 0xFFFFFFFF, 0xFFFFFFFE, 0xFFFFFFFD
header = bytes.fromhex("d0cf11e0a1b11ae1") + bytes(16) + struct.pack("<5H", 62, 3, 0xFFFE, 9, 6) + bytes(6)
header += struct.pack("<9I", 0, 1, 1, 0, 4096, end, 0, end, 0) + struct.pack("<109I", 0, *([free] * 108))


def _directory(name: str, kind: int, child: int, start: int, size: int) -> bytes:
    label = (name + "\0").encode("utf-16le")
    return (
        struct.pack("<64sHBBIII", label, len(label), kind, 1, free, free, child)
        + bytes(36)
        + struct.pack("<IQ", start, size)
    )


entries = _directory("Root Entry", 5, 1, end, 0) + _directory("Workbook", 2, free, 2, 4096) + bytes(256)
with Path("io_reader.xls").open("wb") as target:
    target.write(
        header + struct.pack("<128I", fat, end, 3, 4, 5, 6, 7, 8, 9, end, *([free] * 118)) + entries + workbook
    )

# Deliberately invalid source fixtures for file validation.
with ZipFile("io_reader_unsafe.zip", "w") as archive:
    archive.writestr(ZipInfo("../bad.csv"), b"1,2\n")
    archive.writestr(ZipInfo("2020.csv"), b"20,5,70,5\n20,0,10,20\n")
original = Path("io_reader.zip").read_bytes()
for key, size in [("oversize", 150000000), ("understated", 1)]:
    damaged = bytearray(original)
    struct.pack_into("<I", damaged, 22, size)
    struct.pack_into("<I", damaged, damaged.index(b"PK\x01\x02") + 24, size)
    Path(f"io_reader_{key}.zip").write_bytes(damaged)

# ICIO release markers and reference years have different meanings.
for label, members in [
    ("year", ["ICIO2023_2019.csv"]),
    ("years", ["ICIO2023.csv", "2019/ICIO2023_2019.csv", "first/ICIO2023_2020.csv", "other/ICIO2023_2020.csv"]),
    ("conflict", ["2020/ICIO2023_2019.csv"]),
]:
    with ZipFile(f"io_reader_{label}.zip", "w") as archive:
        for member in members:
            archive.writestr(ZipInfo(member), b",USA_A,USA_HFCE\nUSA_A,1,2\n")
