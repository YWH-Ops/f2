extends Node
## 客户端数据表仓库：data/tables/*.tbl（JSON 明文，扩展名改 .tbl 避免被当资源导入）。
## 主键 = _schema 里该表的 fields[0]。

const DIR := "res://data/tables"

var schema: Dictionary = {}
var _rows: Dictionary = {}   # table -> Array
var _idx: Dictionary = {}    # table -> {key -> row}
var load_ms: int = 0


func _ready() -> void:
	load_all()


func load_all() -> void:
	var t0 := Time.get_ticks_msec()
	schema = _read_json(DIR + "/_schema.tbl", {})
	for t in schema.keys():
		var p := "%s/%s.tbl" % [DIR, t]
		if not FileAccess.file_exists(p):
			continue
		var arr: Variant = _read_json(p, [])
		if typeof(arr) != TYPE_ARRAY:
			continue
		_rows[t] = arr
		var fields: Array = (schema[t] as Dictionary).get("fields", [])
		if fields.is_empty():
			continue
		var key := String(fields[0])
		var m := {}
		for r in arr:
			if r is Dictionary:
				m[_norm_key(r.get(key))] = r
		_idx[t] = m
	load_ms = Time.get_ticks_msec() - t0
	Log.info("表加载完成：%d 张 / %d 行 / %d ms" % [_rows.size(), total_rows(), load_ms])


func has_table(t: String) -> bool:
	return _rows.has(t)


func all(t: String) -> Array:
	return _rows.get(t, [])


func row(t: String, id: Variant) -> Dictionary:
	var m: Dictionary = _idx.get(t, {})
	var r: Variant = m.get(_norm_key(id))
	if r == null and id is String and String(id).is_valid_int():
		r = m.get(int(id))
	return r if r is Dictionary else {}


## JSON 里的整数在 Godot 里是 float（100001.0），索引键必须归一，否则按 int 查不到。
func _norm_key(v: Variant) -> Variant:
	if v is float:
		var fv := v as float
		if is_equal_approx(fv, roundf(fv)):
			return int(roundf(fv))
		return fv
	if v is String and (v as String).is_valid_int():
		return int(v)
	return v


func rows(t: String) -> Array:
	return _rows.get(t, [])


func find(t: String, field: String, value: Variant) -> Array:
	var out := []
	for r in _rows.get(t, []):
		if r is Dictionary and r.get(field) == value:
			out.append(r)
	return out


func total_rows() -> int:
	var n := 0
	for t in _rows.keys():
		n += (_rows[t] as Array).size()
	return n


func _read_json(path: String, fallback: Variant) -> Variant:
	if not FileAccess.file_exists(path):
		Log.warn("表文件缺失：" + path)
		return fallback
	var s := FileAccess.get_file_as_string(path)
	var v: Variant = JSON.parse_string(s)
	if v == null:
		Log.err("表解析失败：" + path)
		return fallback
	return v
