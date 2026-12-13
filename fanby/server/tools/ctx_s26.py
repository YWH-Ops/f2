"""S26：把 dispatch() 里 6 个跨分支标志改写成 CmdCtx 字段。

规则：
  - 只处理 `pub(crate) fn dispatch(` 之后的文本（结构体定义在函数之前，不能碰）；
  - 跳过整行注释；跳过落在字符串字面量里的匹配（按未转义双引号切出区间）；
  - 精确词边界 + 负向后视，避免 `conquer` 命中 `conquer_denied`、避免二次加前缀。

不改行数（纯文本替换），写盘前逐条打印行号便于核对。
"""
import io
import re

PATH = r"E:\f2\fanby\server\src\exec\dispatch.rs"
NAMES = ["conquer_denied", "conquer", "nation_new", "drop_started", "refresh_attr", "event_changed"]


def string_spans(line):
    spans, i, n = [], 0, len(line)
    start = None
    while i < n:
        c = line[i]
        if c == "\\":
            i += 2
            continue
        if c == '"':
            if start is None:
                start = i
            else:
                spans.append((start, i))
                start = None
        i += 1
    if start is not None:
        spans.append((start, n))
    return spans


src = io.open(PATH, encoding="utf-8").read()
cut = src.index("pub(crate) fn dispatch(")
head, body = src[:cut], src[cut:]

lines = body.split("\n")
changes = 0
for i, line in enumerate(lines):
    if line.lstrip().startswith("//"):
        continue
    spans = string_spans(line)
    new = line
    for name in NAMES:
        pat = re.compile(r"(?<![\w.])" + name + r"\b")
        out = []
        last = 0
        for m in pat.finditer(new):
            if any(a <= m.start() <= b for a, b in spans):
                continue
            out.append(new[last:m.start()])
            out.append("cx.")
            last = m.start()
            changes += 1
        if out:
            out.append(new[last:])
            new = "".join(out)
            # 长度变了，字符串区间要重算
            spans = string_spans(new)
    if new != line:
        lines[i] = new
        print(f"{i + 1:>5}: {new.strip()[:120]}")

io.open(PATH, "w", encoding="utf-8", newline="").write(head + "\n".join(lines))
print("replacements:", changes)
