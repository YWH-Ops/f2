# -*- coding: utf-8 -*-
"""Build stardust_cn4.apk = stardust_cn3.apk + 客户端体力上限 patch。

需求：卡牌体力上限 150。客户端把体力上限写死在 ConfigData.jsc 里：
  * HERO_ENERGY_MAX（英雄详情「体力 X/上限」的分母）。

ConfigData.jsc 代码段基址 = 0x9A，所以文件偏移 = 代码偏移 + 0x9A。
四个相邻常量（configdata.dis 00451..00470）在文件里是：
  0x4EB  HERO_ENERGY_MAX_PACK  = 1000000  (bc 0f 42 40)
  0x4F4  HERO_ENERGY_MAX       = 1000000  (bc 0f 42 40)  <- 只改这个
  0x4FD  ENERGY_COST_MOVE      =  200000  (bc 03 0d 40)
  0x506  ENERGY_GIVE_BACK      =  100000  (bc 01 86 a0)

后两个**不用改**，它们已经就是需求要的数：
  * UserData.getHeroEnergyMoveNeed() = ENERGY_COST_MOVE（新手期 *0.5），
    也就是「每张出战卡出征消耗 20（新手区 10）体力」的门槛；
    服务端 AttrHero.energy 单位是万分之一体力，200000 正好 = 20。
  * 撤退确认框的提示参数 = floor(ENERGY_COST_MOVE / 20000) = 10，
    也就是「中途撤回消耗 10 体力」。
  * OpArmyMoveConfirm.getArmyMoveEnergyCost() 返回字面量 20
    （新手期 floor(20/2)=10），出征确认框显示的成本已经对了。

jsc 指令编码：uint24 = 0xBC + 3 字节大端。
  1000000 = bc 0f 42 40  ->  1500000 = bc 16 e3 60

jsc 加密格式 EF FE 80：只有前 128 字节 payload 是 RC4 加密的，其余明文。
patch 偏移 0x4F4 > 128，落在明文区；仍按原格式把前 128 字节重新
加密一遍（幂等），保持文件结构不变。
"""
import hashlib
import os
import subprocess
import sys
import zipfile

sys.stdout.reconfigure(encoding="utf-8")

SRC = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn3.apk"
DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn4.apk"
BLOB = ("assets/resourceclient_encrypt/84426a9f64ec/"
        "864k1608164J795t42s35582697N2600C2g3592389M1.jsc")
KEYSTORE = r"E:\f2\fanby\_peek\debug.keystore"
# patch 前的 ConfigData.jsc（与 _peek/decrypted/84426a9f64ec/864k...jsc 一致）
PLAIN_MD5 = "72ddbf0a8d1bea265dfe48251df534a3"

# (偏移, 原 4 字节, 新 4 字节, 说明)
PATCHES = [
    (0x4F4, b"\xbc\x0f\x42\x40", b"\xbc\x16\xe3\x60", "HERO_ENERGY_MAX 1000000 -> 1500000"),
]

# 旁边三个常量必须保持原值（它们已经符合需求，见文件头注释）
KEEP = [
    (0x4EB, b"\xbc\x0f\x42\x40", "HERO_ENERGY_MAX_PACK"),
    (0x4FD, b"\xbc\x03\x0d\x40", "ENERGY_COST_MOVE"),
    (0x506, b"\xbc\x01\x86\xa0", "ENERGY_GIVE_BACK"),
]


def rc4(key, data):
    S = list(range(256))
    j = 0
    for i in range(256):
        j = (j + S[i] + key[i % len(key)]) & 255
        S[i], S[j] = S[j], S[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + S[i]) & 255
        S[i], S[j] = S[j], S[i]
        out.append(b ^ S[(S[i] + S[j]) & 255])
    return bytes(out)


def main():
    zf = zipfile.ZipFile(SRC)
    data = zf.read(BLOB)
    assert data[:3] == b"\xef\xfe\x80", data[:3].hex()
    key = BLOB.split("/")[-1][0:20:2].encode()
    plain = rc4(key, data[3:3 + 128]) + data[3 + 128:]
    md5 = hashlib.md5(plain).hexdigest()
    print("ConfigData.jsc plain md5:", md5, "len", len(plain))
    assert md5 == PLAIN_MD5, "解密结果与预期不符，偏移不可信"

    for off, old, new, desc in PATCHES:
        got = plain[off:off + 4]
        assert got == old, f"{desc}: 偏移 0x{off:X} 是 {got.hex()}，期望 {old.hex()}"
        print(f"  0x{off:X} {old.hex()} -> {new.hex()}  {desc}")

    # 相邻常量必须保持原值（只改了该改的那一个）
    for off, want, desc in KEEP:
        assert plain[off:off + 4] == want, f"{desc} 被误改: {plain[off:off+4].hex()}"
        print(f"  0x{off:X} {want.hex()} 保持不变（{desc}）")

    patched = bytearray(plain)
    for off, old, new, _ in PATCHES:
        patched[off:off + 4] = new
    blob_new = b"\xef\xfe\x80" + rc4(key, bytes(patched[:128])) + bytes(patched[128:])
    assert len(blob_new) == len(data)

    if os.path.exists(DST):
        os.remove(DST)
    zo = zipfile.ZipFile(DST, "w")
    for info in zf.infolist():
        if info.filename == BLOB:
            zo.writestr(info, blob_new, compress_type=info.compress_type)
            continue
        if info.filename.startswith("META-INF/"):
            continue  # 旧签名丢掉，最后用 debug keystore 重签
        zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
    zo.close()
    zf.close()
    print("wrote", DST, os.path.getsize(DST))

    res = subprocess.run(
        ["jarsigner", "-keystore", KEYSTORE, "-storepass", "android",
         "-sigalg", "SHA256withRSA", "-digestalg", "SHA-256", DST, "androiddebugkey"],
        capture_output=True, text=True)
    print("jarsigner rc:", res.returncode)
    if res.returncode != 0:
        print(res.stdout[-2000:])
        print(res.stderr[-2000:])
        sys.exit(1)
    res = subprocess.run(["jarsigner", "-verify", DST], capture_output=True, text=True)
    print("verify:", (res.stdout or res.stderr).strip()[:200])


if __name__ == "__main__":
    main()
