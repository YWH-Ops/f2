# -*- coding: utf-8 -*-
"""改名可行性探测（只读，不改任何文件）。

前提：客户端英雄/技能名不在服务端 —— 服务端 `HeroBase` 没有 name 字段，
`xianxia_names.txt` 是给客户端 `.jsc` 用的改名映射。

本脚本检查：在客户端语言 bundle 的 UTF-16LE 常量区里，每个映射的
`old` 名是否能**唯一命中**，从而支持「等长原地替换」。
"""
import collections
import io
import os

ROOT = r"E:\f2\fanby"
JSC = os.path.join(
    ROOT,
    "_peek",
    "decrypted",
    "1a22d49db891",
    "5atP0l88Qie9z4462911048d121114EB47748W08l4H6.jsc",
)
NAMES = os.path.join(ROOT, "server", "data", "xianxia_names.txt")

data = open(JSC, "rb").read()
rows = []
with io.open(NAMES, encoding="utf-8") as f:
    for line in f:
        p = line.rstrip("\n").split("\t")
        if len(p) >= 4:
            rows.append(p)

print("映射行数:", len(rows))
by_key = collections.Counter(r[0] for r in rows)
print("按键:", dict(by_key))

# 同 key 下 old 名是否唯一（"未开放" 这类会被多个 id 共用）
old_owner = collections.defaultdict(set)
for key, hid, old, new in rows:
    old_owner[(key, old)].add(hid)

stat = collections.Counter()
skipped = []
for key, hid, old, new in rows:
    if len(old) != len(new):
        stat["长度不等"] += 1
        skipped.append((key, hid, old, new, "长度不等"))
        continue
    if len(old_owner[(key, old)]) > 1:
        stat["old 被多个 id 共用"] += 1
        skipped.append((key, hid, old, new, "共用"))
        continue
    n = data.count(old.encode("utf-16-le"))
    if n == 0:
        stat["jsc 里没这个名"] += 1
        skipped.append((key, hid, old, new, "未命中"))
    elif n > 1:
        stat["jsc 里出现多次"] += 1
        skipped.append((key, hid, old, new, f"出现{n}次"))
    else:
        stat["可直接替换"] += 1

for k, v in stat.items():
    print(f"  {k}: {v}")
print("跳过样例:", skipped[:8])
