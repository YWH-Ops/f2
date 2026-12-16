class_name PbReader
extends RefCounted
## 最小 proto2 wire 读取器，只负责 v52 登录属性所需的 varint/length-delimited。
## 不生成代码、不依赖外部 protobuf；未知字段直接跳过，保持前向兼容。

var data: PackedByteArray
var pos: int = 0

func _init(bytes: PackedByteArray = PackedByteArray()) -> void:
	data = bytes

func eof() -> bool:
	return pos >= data.size()

func read_varint() -> int:
	var value: int = 0
	var shift: int = 0
	for i in range(10):
		if pos >= data.size():
			push_error("PB: unexpected EOF in varint")
			return 0
		var b: int = data[pos]
		pos += 1
		value |= (b & 0x7f) << shift
		if b < 0x80:
			return value
		shift += 7
	push_error("PB: varint too long")
	return 0

func read_bytes() -> PackedByteArray:
	var n: int = read_varint()
	if n < 0 or pos + n > data.size():
		push_error("PB: invalid length-delimited field: %d" % n)
		pos = data.size()
		return PackedByteArray()
	var out := data.slice(pos, pos + n)
	pos += n
	return out

func read_string() -> String:
	return read_bytes().get_string_from_utf8()

## 返回 [field_number, wire_type]；field=0 表示结束/损坏。
func read_tag() -> Array:
	var tag: int = read_varint()
	if tag <= 0:
		return [0, 0]
	return [tag >> 3, tag & 7]

func skip(wire_type: int) -> void:
	match wire_type:
		0:
			read_varint()
		1:
			pos += 8
		2:
			read_bytes()
		5:
			pos += 4
		_:
			push_error("PB: unsupported wire type %d" % wire_type)
			pos = data.size()

func as_int32(v: int) -> int:
	# 服务端字段多为 int32，负数以 10 字节 varint 编码。
	return v if v < 0x80000000 else v - 0x100000000
