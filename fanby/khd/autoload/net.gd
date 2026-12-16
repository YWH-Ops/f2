extends Node
## 原版 TCP 网关：10 字节头 + XOR，505/3 为 JSON+PB 命令通道。
## 登录 450 -> 403，随后 501；所有 90005 推送交给 Session/UserStore。

const SnappyCodec = preload("res://autoload/snappy.gd")
const KEY_BYTES := "Pinot20161213"
var _key: PackedByteArray = KEY_BYTES.to_ascii_buffer()
const HEADER_SIZE := 10
const MAGIC := "$-$"
const MAX_BODY := 0x60000
const CL_ASK_LOGIN := 450
const LC_RET_CHAR_LOGIN := 403
const GC_JSON_CMD := 3
const CG_CONNECT := 501
const CG_JSON_CMD := 505

var socket: StreamPeerTCP = StreamPeerTCP.new()
var host: String = "127.0.0.1"
var port: int = 9100
var connected: bool = false
var connecting: bool = false
var server_time_ms: int = 0
var _buffer := PackedByteArray()
var _write_buffer := PackedByteArray()
var _login_ok: bool = false

signal connection_state_changed(state: int, message: String)
signal login_reply(packet_id: int, body: PackedByteArray)
signal json_command(cmd_id: int, json: Variant, pb: PackedByteArray)
signal raw_packet(packet_id: int, body: PackedByteArray)

func _ready() -> void:
	process_mode = Node.PROCESS_MODE_ALWAYS

func _process(_delta: float) -> void:
	if connecting:
		socket.poll()
		var status := socket.get_status()
		if status == StreamPeerTCP.STATUS_CONNECTED:
			connecting = false
			connected = true
			connection_state_changed.emit(status, "已连接")
		elif status == StreamPeerTCP.STATUS_ERROR or status == StreamPeerTCP.STATUS_NONE:
			connecting = false
			connected = false
			connection_state_changed.emit(status, "无法连接服务器")
	if not connected:
		return
	socket.poll()
	var state := socket.get_status()
	if state != StreamPeerTCP.STATUS_CONNECTED:
		connected = false
		connection_state_changed.emit(state, "连接已断开")
		return
	var available: int = socket.get_available_bytes()
	if OS.get_cmdline_user_args().has("--debug-net") and available > 0:
		print("NET RX available=", available, " old_buffer=", _buffer.size())
	_flush_write()
	if available > 0:
		var received := socket.get_data(available)
		if received[0] == OK:
			_buffer.append_array(received[1])
			_drain()
			if OS.get_cmdline_user_args().has("--debug-net"):
				print("NET RX drained buffer=", _buffer.size())

func connect_to(server_host: String = "", server_port: int = 0) -> Error:
	if server_host != "":
		host = server_host
	if server_port > 0:
		port = server_port
	close()
	_buffer.clear()
	_write_buffer.clear()
	var err := socket.connect_to_host(host, port)
	connecting = err == OK
	connection_state_changed.emit(StreamPeerTCP.STATUS_CONNECTING, "正在连接 %s:%d" % [host, port])
	return err

func close() -> void:
	if socket.get_status() != StreamPeerTCP.STATUS_NONE:
		socket.disconnect_from_host()
	socket = StreamPeerTCP.new()
	connected = false
	connecting = false

func send_packet(packet_id: int, body: PackedByteArray = PackedByteArray()) -> Error:
	if not connected:
		return ERR_UNCONFIGURED
	var packet := PackedByteArray()
	packet.resize(HEADER_SIZE + body.size())
	packet.encode_u16(0, packet_id)
	packet.encode_u32(2, 0)
	var length: int = body.size()
	packet[6] = length & 0xff
	packet[7] = (length >> 8) & 0xff
	packet[8] = (length >> 16) & 0xff
	packet[9] = 0
	for i in range(body.size()):
		packet[HEADER_SIZE + i] = body[i]
	for i in range(packet.size()):
		packet[i] = packet[i] ^ _key[i % _key.size()]
	_write_buffer.append_array(packet)
	_flush_write()
	return OK

func _flush_write() -> void:
	if not connected or _write_buffer.is_empty():
		return
	var result: Array = socket.put_partial_data(_write_buffer)
	if result[0] != OK:
		push_warning("Net: 发送失败 %d" % result[0])
		return
	var sent: int = result[1]
	if sent > 0:
		_write_buffer = _write_buffer.slice(sent)

func send_cla_login(account: String = "10001", platform: String = "android", version: String = "0.2.30") -> Error:
	# 与 v52/服务端 flow_test 一致：[type, account, channels, 1, version, ...]。
	var info := JSON.stringify([0, account, ["zh-test"], 1, version + ".7740", "", platform, "cn", "zh"])
	var raw := info.to_utf8_buffer()
	if raw.size() > 255:
		return ERR_INVALID_PARAMETER
	var body := PackedByteArray([raw.size()])
	body.append_array(raw)
	_login_ok = false
	return send_packet(CL_ASK_LOGIN, body)

func send_cg_connect() -> Error:
	# 服务端只按包 id 识别，空 body 即连接游戏服。
	return send_packet(CG_CONNECT)

func send_json(cmd_id: int, payload: Variant = {}) -> Error:
	var text := JSON.stringify(payload)
	var raw := text.to_utf8_buffer()
	var body := PackedByteArray()
	body.resize(8)
	body.encode_u32(0, cmd_id)
	body.encode_u32(4, raw.size())
	body.append_array(raw)
	return send_packet(CG_JSON_CMD, body)

func _drain() -> void:
	_discard_to_magic()
	while _buffer.size() >= 3 + HEADER_SIZE:
		if _buffer.slice(0, 3).get_string_from_ascii() != MAGIC:
			_discard_to_magic()
			if _buffer.size() < 3 + HEADER_SIZE:
				return
		# MAGIC 是明文，不参与 XOR；包头从下标 3 开始。
		var header := _buffer.slice(3, 3 + HEADER_SIZE)
		_mask(header)
		var packet_id: int = header.decode_u16(0)
		var body_len: int = int(header[6]) | (int(header[7]) << 8) | (int(header[8]) << 16)
		if body_len > MAX_BODY:
			push_error("Net: invalid body length %d" % body_len)
			close()
			return
		var total := 3 + HEADER_SIZE + body_len
		if _buffer.size() < total:
			return
		var packet := _buffer.slice(3, total)
		_buffer = _buffer.slice(total)
		_mask(packet)
		var body := packet.slice(HEADER_SIZE)
		raw_packet.emit(packet_id, body)
		if packet_id == LC_RET_CHAR_LOGIN:
			_login_ok = true
			login_reply.emit(packet_id, body)
		elif packet_id == GC_JSON_CMD:
			_parse_gc_json(body)

func _discard_to_magic() -> void:
	var magic := MAGIC.to_ascii_buffer()
	if _buffer.size() < 3:
		return
	var found := -1
	for i in range(_buffer.size() - 2):
		if _buffer[i] == magic[0] and _buffer[i + 1] == magic[1] and _buffer[i + 2] == magic[2]:
			found = i
			break
	if found > 0:
		_buffer = _buffer.slice(found)
	elif found < 0 and _buffer.size() > 2:
		# 保留末尾两字节，防止 magic 被 TCP 分片拆开。
		_buffer = _buffer.slice(_buffer.size() - 2)

func _mask(buf: PackedByteArray) -> void:
	for i in range(buf.size()):
		buf[i] = buf[i] ^ _key[i % _key.size()]

func _parse_gc_json(body: PackedByteArray) -> void:
	if body.size() < 12:
		return
	var cmd_id: int = body.decode_u32(0)
	var json_len: int = body.decode_u32(4)
	if json_len < 0 or 8 + json_len + 4 > body.size():
		push_error("Net: malformed GCJsonCmd %d" % cmd_id)
		return
	var raw := body.slice(8, 8 + json_len)
	var parsed: Variant = {}
	if raw.size() > 0:
		var text := raw.get_string_from_utf8()
		var result: Variant = JSON.parse_string(text)
		if result == null and text.strip_edges() not in ["", "null"]:
			push_warning("Net: invalid JSON cmd=%d text=%s" % [cmd_id, text.left(160)])
		else:
			parsed = result
	var pb_len_offset := 8 + json_len
	var pb_len: int = body.decode_u32(pb_len_offset)
	var pb := PackedByteArray()
	if pb_len > 0 and pb_len_offset + 4 + pb_len <= body.size():
		pb = body.slice(pb_len_offset + 4, pb_len_offset + 4 + pb_len)
		var decoded: Variant = SnappyCodec.decode(pb)
		if decoded is PackedByteArray:
			pb = decoded
		else:
			push_warning("Net: cmd=%d PB 不是合法 Snappy，保留原始字节" % cmd_id)
	json_command.emit(cmd_id, parsed, pb)
