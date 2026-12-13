# 按 cargo 的 unused_imports 警告，删掉指定目录下拆分文件里多余的 use 行。
# 用法: python prune_unused_imports.py src/logic/user
#
# 防呆：每轮删完后重新编译，如果出现 error（说明删的是真需要的，例如
# 只在 `static X: OnceLock<..>` 里出现、编译器在别的错误下判成 unused），
# 立刻把这一轮删掉的行原样写回并退出，不留半坏状态。
import os, re, subprocess, sys

ROOT = r"E:\f2\fanby\server"
DIR = os.path.join(ROOT, sys.argv[1] if len(sys.argv) > 1 else r"src\game\guild")
CARGO = os.path.join(os.environ["USERPROFILE"], ".cargo", "bin", "cargo.exe")

def build():
    p = subprocess.run([CARGO, "build", "--release"], cwd=ROOT,
                       capture_output=True, text=True, encoding="utf-8", errors="replace")
    return p.returncode, p.stdout + p.stderr

def count_errors(out):
    return sum(1 for ln in out.split("\n") if ln.startswith("error"))

def hits_of(out):
    hits, lines = [], out.split("\n")
    for i, ln in enumerate(lines):
        if ln.startswith("warning: unused import"):
            for j in range(i + 1, min(i + 5, len(lines))):
                m = re.search(r"-->\s+(\S+):(\d+):", lines[j])
                if m:
                    hits.append((os.path.basename(m.group(1)), int(m.group(2))))
                    break
    return hits

for rnd in range(1, 6):
    code, out = build()
    base_err = count_errors(out)
    hits = [(f, l) for f, l in hits_of(out) if os.path.exists(os.path.join(DIR, f))]
    if not hits:
        print(f"round {rnd}: 无 unused_imports 警告"); break
    by_file = {}
    for fn, ln in hits:
        by_file.setdefault(fn, set()).add(ln)
    undo = []          # (path, index, line)
    removed = 0
    for fn, lns in by_file.items():
        path = os.path.join(DIR, fn)
        src = open(path, encoding="utf-8").read().split("\n")
        for ln in sorted(lns, reverse=True):
            idx = ln - 1
            if 0 <= idx < len(src) and src[idx].lstrip().startswith("use "):
                undo.append((path, idx, src[idx]))
                del src[idx]; removed += 1
        open(path, "w", encoding="utf-8", newline="\n").write("\n".join(src))
    code, out = build()
    if count_errors(out) > base_err:
        print(f"round {rnd}: 删完出现新 error，回滚 {len(undo)} 条")
        for path, idx, line in sorted(undo, key=lambda x: (x[0], -x[1])):
            src = open(path, encoding="utf-8").read().split("\n")
            src.insert(idx, line)
            open(path, "w", encoding="utf-8", newline="\n").write("\n".join(src))
        build()
        break
    print(f"round {rnd}: 删 {removed} 条 use {sorted(by_file)}，编译 0 error")
    if removed == 0:
        break

code, out = build()
print("最终 exit", code, "warnings", sum(1 for ln in out.split("\n") if ln.startswith("warning:")),
      "errors", count_errors(out))
