extends Node
## 用户态缓存：登录后的 uid / 名字 / 资源 / 属性。
## 服务端 90005（AttrUserRes / AttrHero / AttrUserSkill 等增量）落地在这里，
## UI 只订阅信号，不直接碰网络层。

signal res_changed(kind: String, value: Variant)
signal heroes_changed()
signal profile_changed()

var uid: int = 0
var user_name: String = ""
var region: int = 0
var guild_id: int = 0

## 资源：food/wood/stone/iron/money/...
var res: Dictionary = {}
## 武将：uid -> 行字典
var heroes: Dictionary = {}


func reset() -> void:
	uid = 0
	user_name = ""
	region = 0
	guild_id = 0
	res.clear()
	heroes.clear()


func set_profile(d: Dictionary) -> void:
	uid = int(d.get("uid", d.get("userid", uid)))
	user_name = String(d.get("name", d.get("username", user_name)))
	region = int(d.get("region", region))
	guild_id = int(d.get("guildId", d.get("union_id", guild_id)))
	profile_changed.emit()


func set_res(kind: String, value: Variant) -> void:
	res[kind] = value
	res_changed.emit(kind, value)


func res_of(kind: String) -> int:
	return int(res.get(kind, 0))


func set_hero(hero: Dictionary) -> void:
	var key: Variant = hero.get("uid", hero.get("heroUid"))
	if key == null:
		return
	heroes[int(key)] = hero
	heroes_changed.emit()


func remove_hero(uid_: int) -> void:
	heroes.erase(uid_)
	heroes_changed.emit()
