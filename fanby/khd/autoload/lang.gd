extends Node
## 语言表：data/i18n/cn.tbl（扁平对象 key -> 中文，10806 条）。
## 面板里的文案存的是 key，运行时 Lang.t(key) 取。

const PATH := "res://data/i18n/cn.tbl"

var _t: Dictionary = {}
var missing: Dictionary = {}   # 缺 key 统计，跑完一轮看哪些没翻

var missing_count: int:
	get:
		return missing.size()


func _ready() -> void:
	var v: Variant = JSON.parse_string(FileAccess.get_file_as_string(PATH)) if FileAccess.file_exists(PATH) else null
	if v is Dictionary:
		_t = v
		Log.info("语言表加载：%d 条" % _t.size())
	else:
		Log.err("语言表加载失败：" + PATH)


func text(key: String, fallback: String = "") -> String:
	if key.is_empty():
		return fallback
	var value := t(key)
	if value == key and not _t.has(key):
		return fallback
	return value.replace("\\n", "\n")


func hero_name(hero_id: int, fallback: String = "") -> String:
	return text("Hero_%d" % hero_id, fallback)


func t(key: String) -> String:
	if key.is_empty():
		return ""
	var v: Variant = _t.get(key)
	if v != null:
		return String(v)
	# 有的字段直接写死中文，不像 key 就原样返回
	if not _looks_like_key(key):
		return key
	missing[key] = int(missing.get(key, 0)) + 1
	return key


func has(key: String) -> bool:
	return _t.has(key)


func _looks_like_key(s: String) -> bool:
	if s.length() > 48:
		return false
	for i in s.length():
		var c := s.unicode_at(i)
		if c > 127:
			return false
	return true
