import json, collections, os

wc = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
cells = {}
for r in wc:
    w = int(r["wid"])
    cells[(w // 10000, w % 10000)] = (int(r["city_type"]), int(r["param"]) % 100)

city = {c for c, v in cells.items() if v[0] in (6, 7, 8)}
seen = set()
comps = []
for c in city:
    if c in seen:
        continue
    stack = [c]
    seen.add(c)
    comp = []
    while stack:
        p = stack.pop()
        comp.append(p)
        for d in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
            q = (p[0] + d[0], p[1] + d[1])
            if q in city and q not in seen:
                seen.add(q)
                stack.append(q)
    comps.append(comp)

print("城节点", len(city), "连通块", len(comps))
print("块大小分布", dict(sorted(collections.Counter(len(c) for c in comps).items())))
big = sorted(comps, key=len, reverse=True)[:6]
for c in big:
    xs = [p[0] for p in c]; ys = [p[1] for p in c]
    lv = collections.Counter(v[1] for p in c for v in [cells[p]])
    print(f"  块 {len(c)} 个: x{xs and min(xs)}-{max(xs)} y{min(ys)}-{max(ys)} 等级{dict(lv)}")

sp = r"E:\f2\fanby\godot_export\02_sprites"
for name in ("terrain_wall", "terrain_city_part", "terrain_city_part2", "terrain_deco"):
    d = os.path.join(sp, name)
    if os.path.isdir(d):
        fs = sorted(f for f in os.listdir(d) if f.lower().endswith(".png"))
        print(f"\n{name}  ({len(fs)}) 前 20: {fs[:20]}")
