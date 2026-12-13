# -*- coding: utf-8 -*-
# 把 characters.txt 英雄列里旧原型遗留的 pointLeft 清零。
# 规则（来自客户端 HeroUtil/DB_hero_level）：点数只在英雄升到 10/20/30/40/50 级时发放，
# 当前所有英雄 level=1，因此 pointLeft 一律应为 0。
import io, shutil, sys
sys.stdout.reconfigure(encoding="utf-8")
P = r"E:\f2\fanby\server\data\characters.txt"
BAK = r"E:\f2\fanby\server\data\characters.txt.bak_pointleft_1114"
shutil.copy(P, BAK)
lines = io.open(P, encoding="utf-8").read().splitlines(keepends=True)
out = []
changed = 0
for line in lines:
    if line.startswith("#") or not line.strip():
        out.append(line); continue
    f = line.rstrip("\n").split("\t")
    if len(f) > 10 and f[10]:
        heroes = []
        for h in f[10].split(";"):
            if not h.strip():
                continue
            parts = h.split(":")
            if len(parts) > 6 and parts[6] != "0":
                changed += 1
                parts[6] = "0"
            heroes.append(":".join(parts))
        f[10] = ";".join(heroes) + ";"
        out.append("\t".join(f) + "\n")
    else:
        out.append(line)
io.open(P, "w", encoding="utf-8", newline="").write("".join(out))
print("zeroed heroes:", changed, "backup:", BAK)
