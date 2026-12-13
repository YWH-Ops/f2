"""检查各账号领地是否与主城连通（四邻域 BFS）。"""
import sys
from pathlib import Path
from collections import deque

data_dir = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("data")
lines = (data_dir / "characters.txt").read_text(encoding="utf-8", errors="replace").splitlines()


def parse_lands(s):
    out = []
    for part in s.split(";"):
        part = part.strip()
        if not part:
            continue
        w = int(part.split(":")[0])
        out.append((w // 10000, w % 10000))
    return out


def isolated(cx, cy, lands):
    """按 SLG 九宫格口径（八邻域，对角算接壤）做 BFS。"""
    S = set(lands)
    # 主城自身也算一个连通源；与它八邻域接壤的地是第一批。
    start = [(x, y) for (x, y) in S
             if abs(x - cx) <= 1 and abs(y - cy) <= 1 and (x, y) != (cx, cy)]
    seen = set(start)
    q = deque(start)
    neighbours = [(dx, dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                  if not (dx == 0 and dy == 0)]
    while q:
        x, y = q.popleft()
        for dx, dy in neighbours:
            n = (x + dx, y + dy)
            if n in S and n not in seen:
                seen.add(n)
                q.append(n)
    return sorted(S - seen)


print("账号        主城        领地数  与主城不连通的飞地")
print("-" * 70)
for line in lines:
    if line.startswith("#") or not line.strip():
        continue
    f = line.split("\t")
    if len(f) < 9:
        continue
    acct = f[0]
    if not (acct.startswith("ai_") or acct == "10001"):
        continue
    try:
        cx, cy = int(f[4]), int(f[5])
    except ValueError:
        continue
    lands = parse_lands(f[8])
    iso = isolated(cx, cy, lands)
    flag = "  <== 飞地!" if iso else ""
    shown = str(iso) if iso else "无"
    print("{:<10s} ({},{})  {:3d}    {}{}".format(acct, cx, cy, len(lands), shown, flag))
