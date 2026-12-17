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
    # terrain_all 的字符经 returnTerrain 映射后就是 BaseTile 图集编号；
    # 不能只保留海陆二值，否则会丢失 20..37 的地貌变化和 40..47 的海岸形状。
    tile_ids = bytearray(N * N)
    deco_ids = bytearray(N * N)
    # 每格一个 res_type；0 表示原版不创建资源（水域、山体、G/H=11/12、已登记城池）。
    resource_codes = bytearray(N * N)
    water_count = mountain_count = 0

    def index(x: int, y: int) -> int:
        return (x - 1) * STRIDE + (y - 1)

    for x in range(1, N + 1):
        for y in range(1, N + 1):
            i = index(x, y)
            t = SPECIAL_CHARS.get(terrain[i], terrain[i])
            is_water = t == 3 or t // 10 == 4 or t // 10 == 1
            d = DECO_CHARS.get(deco[i], deco[i])
            is_mountain = 10 <= d < 20
            p = (x - 1) * N + (y - 1)
            # 常规 ASCII 码即贴图编号；特殊映射 10/13/59/34/26 中只有
            # 10、13、34、26 属于 BaseTile 已有编号，59 没有对应地砖。
            tile_ids[p] = t if 1 <= t <= 255 else 1
            deco_ids[p] = d if 0 <= d <= 255 else 0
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
    write_gray_png(args.out / "world_tile_ids.png", bytes(tile_ids))
    write_gray_png(args.out / "world_deco_ids.png", bytes(deco_ids))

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
    registered: set[int] = set()
    codes: dict[str, int] = {}
    for row in world_rows:
        wid = int(row["wid"])
        x, y = wid // 10000, wid % 10000
        registered.add(wid)
        code = overrides.get(wid)
        if code is None and 1 <= x <= N and 1 <= y <= N:
            code = CODE_OF_CHAR.get(resource[index(x, y)], 11)
        if code is not None:
            codes[str(wid)] = code

    # 与 TerrainController.addResource 一致：terrain=1、非水、非山体、
    # 不在 DB_world_city，且不是没有素材的 11/12 码。
    resource_count = 0
    for x in range(1, N + 1):
        for y in range(1, N + 1):
            wid = x * 10000 + y
            i = index(x, y)
            t = SPECIAL_CHARS.get(terrain[i], terrain[i])
            d = DECO_CHARS.get(deco[i], deco[i])
            if t != 1 or t == 3 or t // 10 in (1, 4) or 10 <= d < 20 or wid in registered:
                continue
            code = int(overrides.get(wid, CODE_OF_CHAR.get(resource[i], 0)))
            if code in (0, 11, 12):
                continue
            resource_codes[(x - 1) * N + y - 1] = code
            resource_count += 1

    table_path = args.table_out / "world_resource_codes.json"
    table_path.write_text(json.dumps(codes, separators=(",", ":"), sort_keys=True), encoding="utf-8")
    write_gray_png(args.out / "world_resource_codes.png", bytes(resource_codes))
    print(f"world terrain: land={N*N-water_count} water={water_count} mountain={mountain_count}")
    print(f"registered resource codes: {len(codes)}; wilderness sprites: {resource_count}")
    print(f"resource codes: {table_path}")
    print(f"masks -> {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
