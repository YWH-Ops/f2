"""给 APK 地图类图集做带标签的拼版，便于肉眼确认素材用途。"""
import sys
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(r"E:\f2\fanby\godot_export\02_sprites")
OUT = Path(r"E:\f2\fanby\khd\docs\shots\hud")


def montage(sheet: str, cell_w: int, cols: int, out_name: str):
    files = sorted([p for p in (ROOT / sheet).glob("*.png")], key=lambda p: p.name)
    if not files:
        print("empty", sheet)
        return
    # 保持原始比例缩放
    first = Image.open(files[0])
    ratio = first.width / first.height
    cell_h = int(cell_w / ratio)
    rows = (len(files) + cols - 1) // cols
    canvas = Image.new("RGB", (cols * cell_w, rows * cell_h), (18, 24, 32))
    d = ImageDraw.Draw(canvas)
    for i, f in enumerate(files):
        im = Image.open(f).convert("RGBA")
        im.thumbnail((cell_w, cell_h), Image.LANCZOS)
        x = (i % cols) * cell_w + (cell_w - im.width) // 2
        y = (i // cols) * cell_h + (cell_h - im.height) // 2
        canvas.paste(im, (x, y), im)
        d.rectangle([ (i % cols) * cell_w, (i // cols) * cell_h,
                      (i % cols) * cell_w + cell_w - 1, (i // cols) * cell_h + cell_h - 1 ],
                    outline=(60, 70, 84))
        d.text(((i % cols) * cell_w + 3, (i // cols) * cell_h + 2), f.stem, fill=(255, 230, 80))
    p = OUT / out_name
    canvas.save(p)
    print(f"{sheet}: {len(files)} -> {p}  cell={cell_w}x{cell_h}")


if __name__ == "__main__":
    montage("terrain_deco", 220, 6, "_apk_deco.png")
    montage("terrain_hill", 320, 3, "_apk_hill.png")
    montage("terrain_city_part", 300, 4, "_apk_citypart.png")
    montage("terrain_city_part2", 300, 4, "_apk_citypart2.png")
    montage("terrain_defend", 200, 6, "_apk_defend.png")
    montage("terrain_flags", 80, 7, "_apk_flags.png")
    montage("terrain_fog", 200, 5, "_apk_fog.png")
    montage("terrain_army_route", 160, 6, "_apk_route.png")
    montage("terrain_army_select", 160, 6, "_apk_armysel.png")
    montage("ui_main_land_select", 240, 4, "_apk_landsel.png")
    montage("ui_main_mini_map", 80, 6, "_apk_minimap.png")
