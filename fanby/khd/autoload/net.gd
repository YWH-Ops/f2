extends Node
## 网络层骨架（M4 填实现）。
## 协议依据 server/src/wire.rs：
##   包 = "$-$"(3B) + [u16 id | u32 reserved | u24 body_len | u8 flags] + body
##   除魔数外整体 XOR，密钥 "Pinot20161213"
##   CGJsonCmd(505) body = u32 cmd | u32 json_len | json
##   GCJsonCmd(3)   body = u32 cmd | u32 json_len | json | u32 pb_len | pb

signal connected()
signal disconnected()
signal push(cmd: int, data: Variant)          # 服务端主动推（如 90005）
signal rtt(ms: int)

const KEY := "Pinot20161213"
const MAGIC := "$-$"
const HEADER := 10

var _peer: StreamPeerTCP
var _buf := PackedByteArray()
var _pending: Dictionary = {}      # cmd -> Array[Callable]
var host: String = "10.0.2.2"
var port: int = 9100


func _ready() -> void:
	set_process(false)
	Log.info("网络层就绪（骨架，M4 接 wire 编解码）")


func is_online() -> bool:
	return _peer != null and _peer.get_status() == StreamPeerTCP.STATUS_CONNECTED


## M4：真实实现。这里先留签名，避免上层代码写死别处。
func connect_to(h: String = host, p: int = port) -> void:
	host = h
	port = p
	Log.warn("connect_to 尚未实现（M4）：%s:%d" % [host, port])
