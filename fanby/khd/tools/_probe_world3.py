import json, collections

wc = json.load(open(r"E:\f2\fanby\khd\data\tables\world_city.tbl", encoding="utf-8"))
pts = []
for r in wc:
    w = int(r["wid"])
    pts.append((w // 10000, w % 10000, int(r["city_type"]), int(r["param"]) % 100, int(r["region"])))

cap = (627, 628)
near = [p for p in pts if (p[0] - cap[0]) ** 2 + (p[1] - cap[1]) ** 2 <= 25]
print("主城 5 格内", len(near), "个：")
for p in sorted(near, key=lambda q: (q[0] - cap[0]) ** 2 + (q[1] - cap[1]) ** 2):
    print(f"  ({p[0]},{p[1]}) 类型{p[2]} 等级{p[3]}")

print("\n主城周边 30 格内等级分布:", dict(collections.Counter(p[3] for p in pts if (p[0]-cap[0])**2+(p[1]-cap[1])**2 <= 900)))
print("全图等级分布:", dict(sorted(collections.Counter(p[3] for p in pts).items())))

# 最近邻距离分布（全图）
import math
xs = sorted(pts)
print("\n区域1 节点数:", len([p for p in pts if p[4] == 1]))
