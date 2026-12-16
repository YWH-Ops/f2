#!/usr/bin/env python3
"""从服务端同源地形串生成 Godot 海陆/山体掩码与地块资源码。

只使用 Python 标准库。坐标 wid=x*10000+y，地形串索引为
(x-1)*1251+(y-1)；输出图像素 (x-1,y-1)，尺寸 1250x1250。
"""
from __future__ import annotations

import argparse
import binascii
import json
import struct
import zlib
from pathlib import Path

N = 1250
STRIDE = 1251
CODE_CHARS = b"abcdefghijklmnopqrstuvwxyzABCDEFGH"
LEVEL_CODES = [
    91, 92, 93, 94, 81, 82, 83, 84, 71, 72, 73, 74, 61, 62, 63, 64,
    51, 52, 53, 54, 41, 42, 43, 44, 31, 32, 33, 34, 22, 23, 24, 25,
    11, 12,
]
CODE_OF_CHAR = {c: code for c, code in zip(CODE_CHARS, LEVEL_CODES)}
SPECIAL_CHARS = {ord("Z"): 10, ord("["): 13, ord("\\"): 59, ord("]"): 34, ord("^"): 26}
DECO_CHARS = {ord("Z"): 10, ord("["): 13, ord("\\"): 59, ord("]"): 34}


def _chunk(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", binascii.crc32(kind + data) & 0xFFFFFFFF)


def write_gray_png(path: Path, values: bytes) -> None:
    if len(values) != N * N:
        raise ValueError(f"expected {N * N} pixels, got {len(values)}")
    raw = b"".join(b"\x00" + values[y * N:(y + 1) * N] for y in range(N))
    png = b"\x89PNG\r\n\x1a\n"
    png += _chunk(b"IHDR", struct.pack(">IIBBBBB", N, N, 8, 0, 0, 0, 0))
    png += _chunk(b"IDAT", zlib.compress(raw, 9))
    png += _chunk(b"IEND", b"")
    path.write_bytes(png)


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    default_server = root.parent / "server" / "data"
    parser = argparse.ArgumentParser()
    parser.add_argument("--server-data", type=Path, default=default_server)
    parser.add_argument("--out", type=Path, default=root / "assets" / "map")
    parser.add_argument("--table-out", type=Path, default=root / "data" / "map")
    args = parser.parse_args()

    terrain = (args.server_data / "terrain_all.bin").read_bytes()
    deco = (args.server_data / "terrain_deco.bin").read_bytes()
    resource = (args.server_data / "terrain_resource.txt").read_bytes()
    expected = STRIDE * STRIDE
    for name, data in [("terrain_all", terrain), ("terrain_deco", deco), ("terrain_resource", resource)]:
        if len(data) != expected:
            raise ValueError(f"{name}: expected {expected} bytes, got {len(data)}")

    land = bytearray(N * N)
    mountain = bytearray(N * N)
    water_count = mountain_count = 0

    def index(x: int, y: int) -> int:
        return (x - 1) * STRIDE + (y - 1)

    for x in range(1, N + 1):
        for y in range(1, N + 1):
            i = index(x, y)
            t = SPECIAL_CHARS.get(terrain[i], terrain[i])
            is_water = t == 3 or t // 10 == 4 or t // 10 == 1
            d = DECO_CHARS.get(deco[i], deco[i])
            is_mountain = d // 10 == 1
            p = (x - 1) * N + (y - 1)
            if not is_water:
                land[p] = 255
            else:
                water_count += 1
            if is_mountain:
                mountain[p] = 255
                mountain_count += 1

    args.out.mkdir(parents=True, exist_ok=True)
    args.table_out.mkdir(parents=True, exist_ok=True)
    write_gray_png(args.out / "world_land.png", bytes(land))
    write_gray_png(args.out / "world_mountain.png", bytes(mountain))

    overrides: dict[int, int] = {}
    override_path = args.server_data / "land_overrides.txt"
    if override_path.exists():
        for line in override_path.read_text(encoding="utf-8").splitlines():
            body = line.split("#", 1)[0].strip()
            if "=" not in body:
                continue
            left, right = body.split("=", 1)
            try:
                overrides[int(left.strip())] = int(right.strip())
            except ValueError:
                pass

    world_rows = json.loads((root / "data" / "tables" / "world_city.tbl").read_text(encoding="utf-8"))
    codes: dict[str, int] = {}
    for row in world_rows:
        wid = int(row["wid"])
        x, y = wid // 10000, wid % 10000
        code = overrides.get(wid)
        if code is None and 1 <= x <= N and 1 <= y <= N:
            code = CODE_OF_CHAR.get(resource[index(x, y)], 11)
        if code is not None:
            codes[str(wid)] = code
    table_path = args.table_out / "world_resource_codes.json"
    table_path.write_text(json.dumps(codes, separators=(",", ":"), sort_keys=True), encoding="utf-8")
    print(f"world terrain: land={N*N-water_count} water={water_count} mountain={mountain_count}")
    print(f"resource codes: {len(codes)} -> {table_path}")
    print(f"masks -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
