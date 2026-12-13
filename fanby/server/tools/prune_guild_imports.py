# S22 收尾：按 cargo 的 unused_imports 警告，逐条删掉拆分后多余的 use 行。
# 只动 src/game/guild/*.rs，最多迭代 4 轮；每轮结束重新编译确认。
import os, re, subprocess, sys

ROOT = r"E:\f2\fanby\server"
DIR = os.path.join(ROOT, "src", "game", "guild")
CARGO = os.path.join(os.environ["USERPROFILE"], ".cargo", "bin", "cargo.exe")

def build():
    p = subprocess.run([CARGO, "build", "--release"], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8", errors="replace")
    return p.returncode, p.stdout + p.stderr

def unused_import_hits(out):
    hits = []
    lines = out.split("\n")
    for i, ln in enumerate(lines):
        if ln.startswith("warning: unused import"):
            for j in range(i + 1, min(i + 5, len(lines))):
                m = re.search(r"-->\s+(\S+):(\d+):", lines[j])
                if m:
                    hits.append((os.path.basename(m.group(1)), int(m.group(2))))
                    break
    return hits

for rnd in range(1, 5):
    code, out = build()
    hits = unused_import_hits(out)
    if not hits:
        print(f"round {rnd}: 没有 unused_imports 警告，停止")
        break
    by_file = {}
    for fn, ln in hits:
        if os.path.exists(os.path.join(DIR, fn)):   # 只处理本次拆出来的文件
            by_file.setdefault(fn, set()).add(ln)
    removed = 0
    for fn, lns in by_file.items():
        path = os.path.join(DIR, fn)
        src = open(path, encoding="utf-8").read().split("\n")
        for ln in sorted(lns, reverse=True):
            idx = ln - 1
            if 0 <= idx < len(src) and src[idx].lstrip().startswith("use "):
                del src[idx]
                removed += 1
        open(path, "w", encoding="utf-8", newline="\n").write("\n".join(src))
    print(f"round {rnd}: 删掉 {removed} 条 use（{sorted(by_file)}）")
    if removed == 0:
        print("警告指向的不是 use 行，停止"); break

code, out = build()
errs = out.count("\nerror")
warns = sum(1 for ln in out.split("\n") if ln.startswith("warning:"))
print("最终: exit", code, "warnings", warns)
