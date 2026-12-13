"""把指定账号从 characters.txt 注释掉（变回未创建状态），
用于让客户端重走"第一次进入游戏"的建号+新手引导流程。"""
import io
import shutil
import sys

chars = sys.argv[1]
account = sys.argv[2]
bak = chars + ".bak2"

shutil.copyfile(chars, bak)
out = []
hit = 0
for line in io.open(chars, encoding="utf-8"):
    if line.startswith(account + "\t"):
        line = "# [reset] " + line
        hit += 1
    out.append(line)
io.open(chars, "w", encoding="utf-8", newline="").writelines(out)
print("reset %s rows=%d -> %s" % (account, hit, chars))
