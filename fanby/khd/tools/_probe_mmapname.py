import json

d = json.load(open(r"E:\f2\fanby\khd\data\tables\client_mini_map_name.tbl", encoding="utf-8"))
print("行数", len(d))
for r in d[:12]:
    print("  ", json.dumps(r, ensure_ascii=False))
print("...")
print("列名:", list(d[0].keys()))
