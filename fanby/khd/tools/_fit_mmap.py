"""用 client_mini_map_name 的 322 个点对，反解 世界(x,y) -> 世界图(u,v) 的映射。"""
import json
import math
from PIL import Image

rows = json.load(open(r"E:\f2\fanby\khd\data\tables\client_mini_map_name.tbl", encoding="utf-8"))
pairs = []
for r in rows:
    w = int(r["wid"])
    xy = (w // 10000, w % 10000)
    g = [p for p in str(r["pos"]).split(";") if p.strip()]
    x, y = [int(v) for v in g[0].split(",")]
    pairs.append((xy[0], xy[1], x + 290, y + 290))

print("点对", len(pairs))
xs = [p[0] for p in pairs]
ys = [p[1] for p in pairs]
us = [p[2] for p in pairs]
vs = [p[3] for p in pairs]
print("世界 x", min(xs), max(xs), " y", min(ys), max(ys))
print("图   u", min(us), max(us), " v", min(vs), max(vs))


def solve(A, b):
    n = len(A[0])
    AtA = [[sum(A[k][i] * A[k][j] for k in range(len(A))) for j in range(n)] for i in range(n)]
    Atb = [sum(A[k][i] * b[k] for k in range(len(A))) for i in range(n)]
    for i in range(n):  # 高斯消元
        p = max(range(i, n), key=lambda r: abs(AtA[r][i]))
        AtA[i], AtA[p] = AtA[p], AtA[i]
        Atb[i], Atb[p] = Atb[p], Atb[i]
        d = AtA[i][i]
        for j in range(i, n):
            AtA[i][j] /= d
        Atb[i] /= d
        for k in range(n):
            if k != i and AtA[k][i]:
                f = AtA[k][i]
                for j in range(i, n):
                    AtA[k][j] -= f * AtA[i][j]
                Atb[k] -= f * Atb[i]
    return Atb


def fit(features, target, name):
    A = [[f(p) for f in features] for p in pairs]
    co = solve(A, target)
    err = []
    for p, t in zip(pairs, target):
        pred = sum(c * f(p) for c, f in zip(co, features))
        err.append(abs(pred - t))
    err.sort()
    print(f"{name}: coef={[round(c,5) for c in co]}  中位误差={err[len(err)//2]:.1f}px  "
          f"P90={err[int(len(err)*0.9)]:.1f}px  max={err[-1]:.1f}px")
    return co


print("\n--- 模型 A：一般仿射 u=a*x+b*y+c ---")
cxa = fit([lambda p: p[0], lambda p: p[1], lambda p: 1.0], us, "u")
cya = fit([lambda p: p[0], lambda p: p[1], lambda p: 1.0], vs, "v")

print("\n--- 模型 B：等距 u=a*(x-y)+c, v=b*(x+y)+d ---")
cxb = fit([lambda p: p[0] - p[1], lambda p: 1.0], us, "u")
cyb = fit([lambda p: p[0] + p[1], lambda p: 1.0], vs, "v")

# 用最好的模型画残差
im = Image.open(r"E:\f2\fanby\godot_export\02_sprites_loose\jpg\jp_0012.jpg").convert("RGB")
W, H = im.size
px = im.load()
worst = []
for p in pairs:
    u = cxa[0] * p[0] + cxa[1] * p[1] + cxa[2]
    v = cya[0] * p[0] + cya[1] * p[1] + cya[2]
    worst.append((math.hypot(u - p[2], v - p[3]), p, u, v))
worst.sort(reverse=True)
print("\n仿射残差最大的 6 个:")
for e, p, u, v in worst[:6]:
    print(f"  wid 推回 ({p[0]},{p[1]}) 表({p[2]},{p[3]}) 拟合({u:.0f},{v:.0f}) 差{e:.0f}px")

out = im.copy()
p2 = out.load()
for e, p, u, v in worst:
    if 0 <= int(p[2]) < W and 0 <= int(p[3]) < H:
        p2[int(p[2]), int(p[3])] = (255, 0, 0)
    if 0 <= int(u) < W and 0 <= int(v) < H:
        p2[int(u), int(v)] = (0, 255, 0)
out.resize((W * 2, H * 2), Image.LANCZOS).save(r"E:\f2\fanby\khd\docs\shots\hud\_mmap_fit2.png")
print("\n红=表内位置 绿=仿射预测 -> docs/shots/hud/_mmap_fit2.png")
