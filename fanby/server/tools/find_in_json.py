"""在 json 中查找字符串出现的上下文。"""
import json
import sys

path = sys.argv[1]
needle = sys.argv[2]
d = json.load(open(path, encoding="utf-8"))
s = json.dumps(d, ensure_ascii=False)
start = 0
while True:
    i = s.find(needle, start)
    if i < 0:
        break
    print("...%s..." % s[max(0, i - 300):i + 120])
    print("---")
    start = i + 1
