class_name Snappy
extends RefCounted
## Snappy block 格式解码器。服务端 PB 段使用 literal/copy 混合流；
## 不依赖第三方库，也不把未压缩 PB 误当成 Snappy。

const MAX_DECOMPRESSED := 32 * 1024 * 1024

## 成功返回 PackedByteArray；输入非法或长度越界返回 null。
static func decode(src: PackedByteArray) -> Variant:
	var header: Variant = _read_varint(src)
	if header == null:
		return null
	var expected: int = header[0]
	var pos: int = header[1]
	if expected < 0 or expected > MAX_DECOMPRESSED:
		return null
	var out := PackedByteArray()
	out.resize(expected)
	var out_pos := 0
	while pos < src.size():
		var tag: int = src[pos]
		pos += 1
		var kind: int = tag & 3
		if kind == 0:
			var length: int = tag >> 2
			if length >= 60:
				var nbytes: int = length - 59
				if nbytes < 1 or nbytes > 4 or pos + nbytes > src.size():
					return null
				length = 0
				for i in range(nbytes):
					length |= int(src[pos + i]) << (8 * i)
				pos += nbytes
			length += 1
			if length <= 0 or pos + length > src.size() or out_pos + length > expected:
				return null
			for i in range(length):
				out[out_pos + i] = src[pos + i]
			pos += length
			out_pos += length
		else:
			var length := 0
			var offset := 0
			if kind == 1:
				if pos >= src.size():
					return null
				length = 4 + ((tag >> 2) & 7)
				offset = ((tag >> 5) & 7) << 8
				offset |= int(src[pos])
				pos += 1
			elif kind == 2:
				if pos + 2 > src.size():
					return null
				length = 1 + (tag >> 2)
				offset = int(src[pos]) | (int(src[pos + 1]) << 8)
				pos += 2
			else:
				if pos + 4 > src.size():
					return null
				length = 1 + (tag >> 2)
				offset = int(src[pos]) | (int(src[pos + 1]) << 8) | (int(src[pos + 2]) << 16) | (int(src[pos + 3]) << 24)
				pos += 4
			if offset <= 0 or offset > out_pos or out_pos + length > expected:
				return null
			# copy 允许重叠，必须逐字节复制。
			for i in range(length):
				out[out_pos] = out[out_pos - offset]
				out_pos += 1
	if out_pos != expected:
		return null
	return out

static func _read_varint(src: PackedByteArray) -> Variant:
	var value := 0
	var shift := 0
	var pos := 0
	for i in range(5):
		if pos >= src.size():
			return null
		var b: int = src[pos]
		pos += 1
		value |= (b & 0x7f) << shift
		if b < 0x80:
			return [value, pos]
		shift += 7
	return null
