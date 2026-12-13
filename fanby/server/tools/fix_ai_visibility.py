# -*- coding: utf-8 -*-
"""S19 收尾：把 game/ai/*.rs 里的条目统一开成 pub(crate)。

为什么必须这么做：子模块之间互相看不见对方的私有项（Rust 的可见性是按模块的，
同 crate 的兄弟模块也不行），而 `ai` 拆成 6 个文件后几乎每个文件都要调别人。
`pub(crate)` 既能被 `pub(crate) use x::*;` 重新导出，也不会把内部结构暴露到 crate 外
（这本来就是个 bin，crate 边界 = 进程边界）。
"""
import io
import os
import re

D = r"E:\f2\fanby\server\src\game\ai"

RULES = [
    (re.compile(r"^fn "), "pub(crate) fn "),
    (re.compile(r"^const "), "pub(crate) const "),
    (re.compile(r"^static "), "pub(crate) static "),
    (re.compile(r"^struct "), "pub(crate) struct "),
    (re.compile(r"^enum "), "pub(crate) enum "),
    (re.compile(r"^type "), "pub(crate) type "),
    (re.compile(r"^    fn "), "    pub(crate) fn "),
    (re.compile(r"^    const "), "    pub(crate) const "),
]

for name in ("plan.rs", "state.rs", "tick.rs", "act.rs", "guild.rs", "admin.rs"):
    p = os.path.join(D, name)
    out = []
    n = 0
    for line in io.open(p, encoding="utf-8").read().split("\n"):
        new = line
        for rx, rep in RULES:
            if rx.match(new):
                new = rx.sub(rep, new, count=1)
                break
        if new != line:
            n += 1
        out.append(new)
    io.open(p, "w", encoding="utf-8", newline="\n").write("\n".join(out))
    print(name, "开可见性", n, "处")
