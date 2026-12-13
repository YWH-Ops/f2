"""S45①：把测试临时目录从 `sd_<tag>_<pid>` 换成带 nonce 的 `testutil::tmp(tag)`。

只改 src/ 下**真正参与编译**的 .rs，跳过所有 `*.bak_*` 备份文件。
两条正则覆盖两种写法：
  1. format!("sd_mail_{}", std::process::id())
  2. format!("sd_guild_{tag}_{}", std::process::id())
  3. format!("sd_chars_{}_{}", tag, std::process::id())
"""

import io
import os
import re

ROOT = r"E:\f2\fanby\server\src"

pat_pid = re.compile(
    r'std::env::temp_dir\(\)\s*\.join\(format!\("(sd_[A-Za-z0-9]+)_\{\}",\s*std::process::id\(\)\)\)'
)
pat_tag_mid = re.compile(
    r'std::env::temp_dir\(\)\s*\.join\(format!\("(sd_[A-Za-z0-9]+)_\{tag\}_\{\}",\s*std::process::id\(\)\)\)'
)
pat_tag_first = re.compile(
    r'std::env::temp_dir\(\)\s*\.join\(format!\("(sd_[A-Za-z0-9]+)_\{\}_\{\}",\s*tag,\s*std::process::id\(\)\)\)'
)

changed = []
for dirpath, _, files in os.walk(ROOT):
    for fn in files:
        if not fn.endswith(".rs") or ".bak_" in fn:
            continue
        p = os.path.join(dirpath, fn)
        src = io.open(p, encoding="utf-8").read()
        orig = src
        src = pat_tag_mid.sub(lambda m: f'crate::testutil::tmp(&format!("{m.group(1)}_{{tag}}"))', src)
        src = pat_tag_first.sub(lambda m: f'crate::testutil::tmp(&format!("{m.group(1)}_{{}}", tag))', src)
        src = pat_pid.sub(lambda m: f'crate::testutil::tmp("{m.group(1)}")', src)
        if src != orig:
            io.open(p, "w", encoding="utf-8", newline="").write(src)
            n = len(pat_pid.findall(orig)) + len(pat_tag_mid.findall(orig)) + len(pat_tag_first.findall(orig))
            changed.append((os.path.relpath(p, ROOT), n))

for p, n in changed:
    print(f"{n:2d}  {p}")
print("文件数", len(changed), "替换点", sum(n for _, n in changed))
