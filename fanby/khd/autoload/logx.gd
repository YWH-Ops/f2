extends Node
## 统一日志：控制台 + user://logs/client.log。
## 面板/网络/数据层都走这里，方便 MCP get_debug_output 直接抓。

const LOG_PATH := "user://logs/client.log"

var _f: FileAccess


func _ready() -> void:
	DirAccess.make_dir_recursive_absolute(LOG_PATH.get_base_dir())
	_f = FileAccess.open(LOG_PATH, FileAccess.WRITE)
	info("=== 启动 v%s / %s / %s ===" % [
		ProjectSettings.get_setting("application/config/version", "?"),
		OS.get_name(), Engine.get_version_info().get("string", "?"),
	])


func info(msg: String) -> void:
	_write("I", msg)


func warn(msg: String) -> void:
	_write("W", msg)


func err(msg: String) -> void:
	_write("E", msg)
	push_error(msg)


func _write(tag: String, msg: String) -> void:
	var line := "[%s][%s] %s" % [Time.get_time_string_from_system(), tag, msg]
	print(line)
	if _f != null:
		_f.store_line(line)
		_f.flush()
