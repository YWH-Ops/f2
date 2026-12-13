extends Node
## 音频：assets/audio/sfx/<文件名>.ogg 与 assets/audio/bgm/<文件名>.ogg
## 文件名沿用导出的 "NN_stream名.ogg"，调用时给不带序号的名字即可（模糊匹配）。

const SFX_DIR := "res://assets/audio/sfx"
const BGM_DIR := "res://assets/audio/bgm"

var _cache: Dictionary = {}     # 文件名 -> AudioStream
var _names: Dictionary = {}     # 去序号后的名字 -> 文件名
var _bgm_player: AudioStreamPlayer
var _sfx_pool: Array[AudioStreamPlayer] = []
var _sfx_i: int = 0


func _ready() -> void:
	_bgm_player = AudioStreamPlayer.new()
	_bgm_player.bus = "Master"
	add_child(_bgm_player)
	for i in 6:
		var p := AudioStreamPlayer.new()
		p.bus = "Master"
		add_child(p)
		_sfx_pool.append(p)
	_scan(SFX_DIR)
	Log.info("音效表：%d 条" % _names.size())


func _scan(dir: String) -> void:
	if not DirAccess.dir_exists_absolute(dir):
		Log.warn("音频目录不存在：" + dir)
		return
	for f in DirAccess.get_files_at(dir):
		if not f.ends_with(".ogg"):
			continue
		var stem := f.get_basename()
		# "22_city_build" -> "city_build"
		var idx := stem.find("_")
		var short := stem.substr(idx + 1) if idx > 0 else stem
		_names[short] = f


func has(name_: String) -> bool:
	return _names.has(name_)


func play_sfx(name_: String, volume_db: float = 0.0) -> void:
	var f: String = _names.get(name_, "")
	if f.is_empty():
		return
	var stream := _load_sfx(f)
	if stream == null:
		return
	var p: AudioStreamPlayer = _sfx_pool[_sfx_i]
	_sfx_i = (_sfx_i + 1) % _sfx_pool.size()
	p.stream = stream
	p.volume_db = volume_db
	p.play()


func play_bgm(name_: String, loop_: bool = true) -> void:
	var f: String = _names.get(name_, "")
	if f.is_empty():
		Log.warn("没有这首 BGM：" + name_)
		return
	var stream := _load_sfx(f)
	if stream == null:
		return
	if stream is AudioStreamOggVorbis:
		(stream as AudioStreamOggVorbis).loop = loop_
	_bgm_player.stream = stream
	_bgm_player.play()


func stop_bgm() -> void:
	_bgm_player.stop()


func _load_sfx(f: String) -> AudioStream:
	if _cache.has(f):
		return _cache[f]
	for d in [SFX_DIR, BGM_DIR]:
		var p: String = String(d) + "/" + f
		if ResourceLoader.exists(p):
			var s: AudioStream = load(p)
			_cache[f] = s
			return s
	return null
