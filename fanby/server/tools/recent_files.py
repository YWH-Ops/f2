"""列出指定目录最近 N 小时内修改的文件。

用法: python recent_files.py <dir> [hours]
"""
import os
import sys
import time

base = sys.argv[1]
hours = float(sys.argv[2]) if len(sys.argv) > 2 else 8
now = time.time()
rows = []
for r, ds, fs in os.walk(base):
    ds[:] = [d for d in ds if d not in ("target", "node_modules", ".git")]
    for f in fs:
        p = os.path.join(r, f)
        try:
            m = os.path.getmtime(p)
        except OSError:
            continue
        if now - m < hours * 3600:
            rows.append((m, p, os.path.getsize(p)))

rows.sort(reverse=True)
for m, p, s in rows[:40]:
    print(time.strftime("%H:%M:%S", time.localtime(m)),
          p.replace(base, ""), s)
