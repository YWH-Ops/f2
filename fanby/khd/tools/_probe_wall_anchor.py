import json

tb = json.load(open(r"E:\f2\fanby\khd\data\map\tileset_apk.tbl", encoding="utf-8"))
sp = tb["sprites"]
for k in sorted(sp):
    if k.startswith("terrain_wall/") and any(x in k for x in ("down", "left", "up", "right")):
        if k.count("/") == 1:
            print(f"  {k:34} {sp[k]}")
print("--- 其他 ---")
for k in ("terrain_flags/flag_3", "terrain_army_route/March_route_icon_1", "terrain_ground_colors/build_ground_1"):
    print(f"  {k:34} {sp.get(k)}")
