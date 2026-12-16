#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""从 v52 APK 或已解密缓存导入 UI 图集，并生成 Godot manifest 与旧路径 alias。

用法：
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
            if "/assets/resourceclient_encrypt/" not in info.filename.replace("\\", "/"):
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
            full = Image.new("RGBA", (source_w, source_h), (0, 0, 0, 0))
            full.alpha_composite(crop, (max(0, sx), max(0, sy)))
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
    selected = CORE if not args.all_atlases else None
    atlases: list[dict] = []
    frames: list[dict] = []
    loose: list[dict] = []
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
            continue
        try:
            texture = find_texture(cache, texture_name, expected, png_index)
            atlas, frame_rows, count = import_atlas(plist, texture, logical, not args.no_frames)
        except Exception as exc:
            print(f"错误：导入 {logical} 失败：{exc}", file=sys.stderr)
            if selected is not None:
                return 2
            continue
        if logical in CORE:
            atlas["legacy_atlas"] = CORE[logical]
            # 同时输出到旧场景使用的 atlas 目录名（文件已按 logical 写入，下面复制目录）。
            legacy_logical = CORE[logical]
            if legacy_logical != logical:
                legacy_src = LEGACY / logical
                legacy_dst = LEGACY / legacy_logical
                if legacy_src.exists() and not args.no_frames:
                    legacy_dst.mkdir(parents=True, exist_ok=True)
                    for p in legacy_src.glob("*.png"):
                        shutil.copy2(p, legacy_dst / p.name)
                    for fr in frame_rows:
                        # manifest 的 atlas 仍是逻辑名；旧路径不需要进入 manifest。
                        pass
        atlases.append(atlas)
        frames.extend(frame_rows)
        print(f"图集 {logical}: {count} 帧")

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
    manifest = {"version": 52, "design_width": 640, "atlases": atlases, "frames": frames, "loose": loose}
    MANIFEST.write_text(json.dumps(manifest, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"完成：{len(atlases)} 图集 / {len(frames)} 帧 / {len(loose)} 已确认散图")
    print(MANIFEST)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
