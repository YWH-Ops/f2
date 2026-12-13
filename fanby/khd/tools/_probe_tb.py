import json

tb = json.load(open(r"E:\f2\fanby\khd\data\map\tileset_apk.tbl", encoding="utf-8"))
sp = tb.get("sprites", {})
print("sprites 总数", len(sp))
for k in ("terrain_city_part/part_119", "terrain_city_part/part_120", "terrain_city_part/part_121",
          "terrain_city_part/part_130", "terrain_flags/flag_1", "terrain_army_select/down_3",
          "terrain_ground_colors/expansion_of_tips_2", "terrain_base_tile_ids/1"):
    print(f"  {k:48} {sp.get(k)}")
