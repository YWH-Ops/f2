#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""从 v52 APK 或已解密缓存导入 UI 图集，并生成 Godot manifest 与旧路径 alias。

用法：
  python3 tools/import_v52_assets.py --cache /tmp/f2_apk_analysis/decrypted
  python3 tools/import_v52_assets.py --cache /tmp/f2_apk_analysis/decrypted --core-only
  python3 tools/import_v52_assets.py --apk ../apk/stardust_v52_signed.apk
  python3 tools/import_v52_assets.py --cache ... --all-atlases --no-frames

依赖：Pillow。APK 解密复用已验证的 EF FE FF / EF FE 80 算法。
不把 APK、混淆文件名或临时缓存作为运行时依赖；运行时只读 assets/manifest。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import plistlib
import re
import shutil
import sys
import zipfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "assets"
ORIGINAL = ASSETS / "original"
LEGACY = ASSETS / "ui" / "atlas"
MANIFEST = ASSETS / "manifest" / "v52_assets.json"

CORE = {
    "Main_UI_Frame_New": "ui_main_frame_new",
    "Main_UI_Buttons": "ui_main_buttons",
    "Main_UI_Icons": "ui_main_icons",
    "Main_UI_Frames": "ui_main_frames",
    "Main_UI_Miscs": "ui_main_miscs",
    "Login_UI": "login_ui",
    "Main_UI_CardFrame": "ui_main_card_frame",
    "Main_UI_LandSelect": "ui_main_land_select",
    "Main_UI_MiniMap": "ui_main_minimap",
    "Main_UI_Backgrounds": "ui_main_backgrounds",
    "Main_UI_Decorates": "ui_main_decorates",
    "MainTop_Effect": "ui_main_top_effect",
}

# 旧地图场景按 terrain_* 目录读帧。值是元组，因为多个 Texture 会合并到同一目录。
# 合并时先到先得；重名帧绝不覆盖，冲突会写入 manifest 并打印。
MAP_LEGACY = {
    "BaseTile": ("terrain_base_tile_ids",),
    "Res": ("terrain_ground_colors",),
    # CityPart 在旧导出工程中主要是城墙，OtherCityPart 才是 part_119..130 等城区。
    # 第一个是 legacy_atlas 主目录，其余是为旧场景/锚点表保留的附加目录。
    "CityPart": ("terrain_city_part", "terrain_wall"),
    "OtherCityPart": ("terrain_city_part",),
    "WallNotHide": ("terrain_city_part", "terrain_city_part2"),
    "Residence": ("terrain_deco",),
    "ArmyPass": ("terrain_army_route",),
    "ArmyDefend": ("terrain_army_defend",),
    "armysign": ("terrain_army_select",),
    "FogTile": ("terrain_fog",),
    "flag": ("terrain_flags",),
    # Deco 是可选的山丘图集；terrain_hill 是旧场景实际使用的目录。
    "Deco": ("terrain_deco", "terrain_hill"),
}
MAP_ATLASES = tuple(MAP_LEGACY)
DEFAULT_ATLASES = CORE | MAP_LEGACY
REQUIRED_MAP_ATLASES = tuple(name for name in MAP_ATLASES if name != "Deco")

# 旧场景中的历史拼写与 APK 帧名不同。这里只增加旧路径别名，不改 manifest 原帧名。
LEGACY_FRAME_ALIASES = {
    "ArmyPass": {
        "March_route_Icon_1.png": ("March_route_icon_1.png",),
    },
}

# 仅登记已经按原图视觉/尺寸确认的散图。未确认项不按尺寸瞎配。
LOOSE = {
    "Texture/LOGO.png": ("641g66j2220K2635n70522806s2979420fy0089c8567.png", "logo"),
    "Texture/btn_login.png": ("57i24m93474865l1N8H927053N187300k5235i84825d.png", "btn_login"),
    "Texture/Card_background.png": ("j5q03542654093980Kd2m5652762m49Wkz07279H1126.png", "card_background"),
    "Texture/K_005.png": ("O94899T98E1130912481R536wy69a32075761524U87l.png", "k_005"),
    "Texture/K_004.png": ("3YLR7c5350R51431670602m0NW51558975F742127bu2.png", "k_004"),
}
# 旧转换工程中的散图序号别名；pn_0068 已由 MainTop imgBg1 的 852×122 原图核对。
LEGACY_LOOSE = {"pn_0068.png": "k_004.png"}


def rc4(key: bytes, data: bytes) -> bytes:
    s = list(range(256))
    j = 0
    for i in range(256):
        j = (j + s[i] + key[i % len(key)]) & 255
        s[i], s[j] = s[j], s[i]
    i = j = 0
    out = bytearray(len(data))
    for k, b in enumerate(data):
        i = (i + 1) & 255
        j = (j + s[i]) & 255
        s[i], s[j] = s[j], s[i]
        out[k] = b ^ s[(s[i] + s[j]) & 255]
    return bytes(out)


def decrypt(apk_name: str, raw: bytes) -> bytes:
    if raw[:2] != b"\xef\xfe":
        return raw
    kind = raw[2]
    key = os.path.basename(apk_name)[:20:2].encode()
    if kind == 0xFF:
        import zlib
        return zlib.decompress(rc4(key, raw[3:]))
    if kind == 0x80:
        return rc4(key, raw[3:131]) + raw[131:]
    raise ValueError(f"unknown marker {kind:#x}")


def prepare_cache(apk: Path | None, cache: Path | None) -> Path:
    if cache:
        return cache
    if not apk:
        raise SystemExit("需要 --apk 或 --cache")
    cache = Path("/tmp/f2_v52_assets_decrypted")
    (cache / "plist").mkdir(parents=True, exist_ok=True)
    (cache / "png").mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(apk) as z:
        for info in z.infolist():
            ext = Path(info.filename).suffix.lower()
            if ext not in (".plist", ".png"):
                continue
            if "resourceclient_encrypt/" not in info.filename.replace("\\", "/").lower():
                continue
            data = decrypt(info.filename, z.read(info))
            category = ext[1:]
            folder = Path(info.filename).parent.name
            dst = cache / category / folder / Path(info.filename).name
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(data)
    return cache


def size_of(value: str) -> tuple[int, int]:
    nums = [int(x) for x in re.findall(r"\d+", value or "")]
    return (nums[0], nums[1]) if len(nums) >= 2 else (0, 0)


def parse_rect(value: str) -> tuple[int, int, int, int]:
    nums = [int(x) for x in re.findall(r"-?\d+", value or "")]
    if len(nums) != 4:
        raise ValueError(f"bad rect {value!r}")
    return tuple(nums)  # type: ignore[return-value]


def find_texture(cache: Path, texture_name: str, expected: tuple[int, int], png_index: list[Path]) -> Path:
    # 先利用同一 APK 目录关系；再按唯一尺寸匹配。核心图集均能唯一命中。
    candidates = []
    for p in png_index:
        try:
            with Image.open(p) as im:
                if im.size == expected:
                    candidates.append(p)
        except Exception:
            pass
    if len(candidates) == 1:
        return candidates[0]
    if not candidates:
        raise FileNotFoundError(f"{texture_name}: 找不到尺寸 {expected} 的 PNG")
    raise RuntimeError(f"{texture_name}: 尺寸 {expected} 有 {len(candidates)} 个候选，拒绝盲配")


def copy_if_needed(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    if dst.exists() and dst.stat().st_size == src.stat().st_size:
        return
    shutil.copy2(src, dst)


def import_atlas(plist_path: Path, texture: Path, logical: str, cut_frames: bool) -> tuple[dict, list[dict], int]:
    with plist_path.open("rb") as f:
        data = plistlib.load(f)
    meta = data.get("metadata", {})
    texture_name = meta.get("textureFileName", texture.name)
    out_dir = ORIGINAL / "textures" / logical
    tex_out = out_dir / texture_name
    copy_if_needed(texture, tex_out)
    image = Image.open(texture).convert("RGBA")
    frames = []
    frame_count = 0
    if cut_frames:
        frame_dir = ORIGINAL / "frames" / logical
        legacy_dir = LEGACY / logical
        frame_dir.mkdir(parents=True, exist_ok=True)
        legacy_dir.mkdir(parents=True, exist_ok=True)
        for name, info in sorted(data.get("frames", {}).items()):
            x, y, w, h = parse_rect(info["frame"])
            rotated = bool(info.get("rotated", False))
            # TexturePacker format 2/3：frame 的 w/h 是图集中的占用尺寸。
            crop_w, crop_h = (h, w) if rotated else (w, h)
            if x < 0 or y < 0 or x + crop_w > image.width or y + crop_h > image.height:
                raise ValueError(f"{texture_name}/{name}: 越界 frame={info['frame']} image={image.size}")
            crop = image.crop((x, y, x + crop_w, y + crop_h))
            if rotated:
                # Cocos 顺时针打包；还原为未旋转的竖图。
                crop = crop.rotate(-90, expand=True)
            sx, sy, sw, sh = parse_rect(info.get("sourceColorRect", f"{{{{0,0}},{{{w},{h}}}}}"))
            source_w, source_h = size_of(info.get("sourceSize", f"{{{w},{h}}}"))
            if source_w <= 0:
                source_w, source_h = crop.size
            if sw <= 0 or sh <= 0:
                sx, sy, sw, sh = 0, 0, crop.width, crop.height
            # format 2 的 sourceColorRect 是去透明边距后的未旋转矩形；
            # 旋转还原后必须与 crop 一致，且四周透明边距必须落在 sourceSize 内。
            if crop.size != (sw, sh):
                raise ValueError(
                    f"{texture_name}/{name}: 裁剪尺寸 {crop.size} 与 sourceColorRect "
                    f"{(sx, sy, sw, sh)} 不一致"
                )
            if sx < 0 or sy < 0 or sx + sw > source_w or sy + sh > source_h:
                raise ValueError(
                    f"{texture_name}/{name}: sourceColorRect {(sx, sy, sw, sh)} "
                    f"超出 sourceSize {(source_w, source_h)}"
                )
            full = Image.new("RGBA", (source_w, source_h), (0, 0, 0, 0))
            full.alpha_composite(crop, (sx, sy))
            frame_name = Path(name).stem + ".png"
            rel = frame_dir / frame_name
            full.save(rel, optimize=False)
            # 旧场景按“去 .png 的帧名.png”引用，保留相同文件名。
            shutil.copy2(rel, legacy_dir / frame_name)
            res_path = "res://" + rel.relative_to(ROOT).as_posix()
            frames.append({"atlas": logical, "name": name, "res_path": res_path})
            frame_count += 1
    atlas = {
        "logical": logical,
        "source_texture": texture_name,
        "texture_size": list(image.size),
        "plist_sha256": hashlib.sha256(plist_path.read_bytes()).hexdigest(),
    }
    return atlas, frames, frame_count


def publish_legacy(
    logical: str,
    frame_rows: list[dict],
    aliases: tuple[str, ...],
    no_frames: bool,
    legacy_sources: dict[tuple[str, str], str],
) -> tuple[dict[str, str], list[dict]]:
    """把已还原的帧复制到旧目录；同名帧归属冲突时保留先导入者。"""
    published: dict[str, str] = {}
    conflicts: list[dict] = []
    if no_frames:
        return published, conflicts
    for alias in aliases:
        if alias != logical:
            (LEGACY / alias).mkdir(parents=True, exist_ok=True)
        for row in frame_rows:
            frame_name = Path(str(row["name"])).stem + ".png"
            src = ORIGINAL / "frames" / logical / frame_name
            output_names = (frame_name,) + LEGACY_FRAME_ALIASES.get(logical, {}).get(frame_name, ())
            for output_name in output_names:
                dst = LEGACY / alias / output_name
                key = (alias, output_name)
                previous = legacy_sources.get(key)
                same_file = (
                    dst.exists()
                    and src.stat().st_size == dst.stat().st_size
                    and hashlib.sha256(src.read_bytes()).digest()
                    == hashlib.sha256(dst.read_bytes()).digest()
                )
                if previous is not None and previous != logical:
                    kept = previous
                elif previous is None and dst.exists() and not same_file:
                    # 也保护此前由其他版本/图集留下、本轮尚未登记来源的旧文件。
                    kept = "existing"
                else:
                    kept = ""
                if kept:
                    conflict = {
                        "atlas": logical,
                        "name": str(row["name"]),
                        "legacy_atlas": alias,
                        "frame": output_name,
                        "kept_atlas": kept,
                        "res_path": "res://" + dst.relative_to(ROOT).as_posix(),
                    }
                    conflicts.append(conflict)
                    print(
                        f"警告：旧路径冲突 {alias}/{output_name}：保留 {kept}，"
                        f"不覆盖 {logical}",
                        file=sys.stderr,
                    )
                    continue
                if src != dst:
                    shutil.copy2(src, dst)
                legacy_sources[key] = logical
                published[f"{alias}/{output_name}"] = logical
    return published, conflicts


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--apk", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--core-only", action="store_true", help="只导入主界面核心图集")
    ap.add_argument("--all-atlases", action="store_true")
    ap.add_argument("--no-frames", action="store_true", help="只复制整图和元数据，不逐帧切图")
    args = ap.parse_args()
    cache = prepare_cache(args.apk, args.cache)
    png_index = list((cache / "png").rglob("*.png"))
    plists = sorted((cache / "plist").rglob("*.plist"))
    selected = set(CORE) if args.core_only else (None if args.all_atlases else set(DEFAULT_ATLASES))
    required = (
        set(CORE)
        if args.core_only
        else set(CORE) | set(REQUIRED_MAP_ATLASES)
    )
    atlases: list[dict] = []
    frames: list[dict] = []
    loose: list[dict] = []
    seen: set[str] = set()
    legacy_sources: dict[tuple[str, str], str] = {}
    legacy_conflicts: list[dict] = []
    for plist in plists:
        try:
            with plist.open("rb") as f:
                data = plistlib.load(f)
        except Exception as exc:
            print(f"跳过无法解析的 plist {plist}: {exc}", file=sys.stderr)
            continue
        texture_name = data.get("metadata", {}).get("textureFileName", "")
        logical = texture_name[:-4] if texture_name.lower().endswith(".png") else texture_name
        if not logical:
            continue
        if selected is not None and logical not in selected:
            continue
        expected = size_of(data.get("metadata", {}).get("size", ""))
        if expected == (0, 0):
            if selected is not None and logical in selected:
                print(f"错误：{logical} 缺少 metadata.size", file=sys.stderr)
                return 2
            continue
        try:
            texture = find_texture(cache, texture_name, expected, png_index)
            atlas, frame_rows, count = import_atlas(plist, texture, logical, not args.no_frames)
        except Exception as exc:
            print(f"错误：导入 {logical} 失败：{exc}", file=sys.stderr)
            if selected is not None:
                return 2
            continue
        aliases = (CORE[logical],) if logical in CORE else MAP_LEGACY.get(logical, ())
        if aliases:
            atlas["legacy_atlas"] = aliases[0]
            if len(aliases) > 1:
                atlas["additional_legacy_atlases"] = list(aliases[1:])
            _, conflicts = publish_legacy(
                logical, frame_rows, aliases, args.no_frames, legacy_sources
            )
            legacy_conflicts.extend(conflicts)
        atlases.append(atlas)
        frames.extend(frame_rows)
        seen.add(logical)
        print(f"图集 {logical}: {count} 帧")

    if selected is not None:
        missing = sorted(required - seen)
        if missing:
            print(f"错误：以下必选图集未成功导入：{', '.join(missing)}", file=sys.stderr)
            return 2

    for logical_path, (filename, alias) in LOOSE.items():
        matches = list((cache / "png").rglob(filename))
        if len(matches) != 1:
            print(f"警告：散图 {logical_path} 命中 {len(matches)} 次，跳过", file=sys.stderr)
            continue
        dst = ORIGINAL / "loose" / (alias + ".png")
        copy_if_needed(matches[0], dst)
        loose.append({"logical": logical_path, "res_path": "res://" + dst.relative_to(ROOT).as_posix()})
    for alias, target in LEGACY_LOOSE.items():
        src = ORIGINAL / "loose" / target
        if src.exists():
            dst = ASSETS / "ui" / "loose" / "png" / alias
            copy_if_needed(src, dst)

    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    manifest = {
        "version": 52,
        "design_width": 640,
        "atlases": atlases,
        "frames": frames,
        "loose": loose,
        "legacy_map_atlases": {name: list(aliases) for name, aliases in MAP_LEGACY.items()},
        "legacy_frame_aliases": LEGACY_FRAME_ALIASES,
        "legacy_conflicts": legacy_conflicts,
    }
    MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"完成：{len(atlases)} 图集 / {len(frames)} 帧 / {len(loose)} 已确认散图")
    print(f"旧路径冲突：{len(legacy_conflicts)}（详见 manifest.legacy_conflicts）")
    print(MANIFEST)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
