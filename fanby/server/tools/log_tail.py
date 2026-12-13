"""读取日志文件尾部，支持按关键词过滤。

用法:
  python log_tail.py <log> [lines]
  python log_tail.py <log> --grep <kw> [lines]
"""
import io
import sys

path = sys.argv[1]
kw = None
n = 80
args = sys.argv[2:]
if args and args[0] == "--grep":
    kw = args[1]
    if len(args) > 2:
        n = int(args[2])
else:
    n = int(args[0]) if args else 80

lines = io.open(path, encoding="utf-8", errors="replace").read().splitlines()
if kw:
    lines = [ln for ln in lines if kw in ln]
print("total=%d matched=%d" % (len(lines), len(lines)))
for ln in lines[-n:]:
    print(ln)
