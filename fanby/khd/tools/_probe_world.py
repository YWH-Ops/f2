import json, math, collections

wc = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
pts = []
for r in wc:
    w = int(r["wid"])
    x, y = w // 10000, w % 10000
    pts.append((x, y, int(r["city_type"]), int(r["param"]) % 100, int(r["region"])))

cap = (627, 628)
for rad in (2, 5, 10, 20, 40):
    near = [p for p in pts if (p[0] - cap[0]) ** 2 + (p[1] - cap[1]) ** 2 <= rad * rad]
    print(f"半径 {rad:>3}: {len(near):>4} 个节点  类型分布 {dict(collections.Counter(p[2] for p in near))}")

print("\n全图类型分布:", dict(collections.Counter(p[2] for p in pts)))
print("区域 1 前 10 个节点:")
for p in [q for q in pts if q[4] == 1][:10]:
    print("  ", p)
EOF = None
