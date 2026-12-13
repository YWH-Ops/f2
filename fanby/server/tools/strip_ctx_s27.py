import io
p = r"E:\f2\fanby\server\src\exec\dispatch.rs"
s = io.open(p, encoding="utf-8").read()
start = s.index("/// `CG_JSON_CMD` 一条命令执行期间跨分支共享的状态（S26 收口）。")
end = s.index("pub(crate) fn dispatch(")
block = s[start:end]
assert block.count("struct CmdCtx") == 1, block[:200]
assert block.rstrip().endswith("}"), repr(block[-80:])
s = s[:start] + s[end:]
s = s.replace("use crate::exec::wire::{self, JsonCmd, Packet};",
              "use crate::exec::ctx::CmdCtx;\nuse crate::exec::wire::{self, JsonCmd, Packet};", 1)
io.open(p, "w", encoding="utf-8", newline="").write(s)
print("removed struct lines:", block.count("\n"))
