"""MuMu 模拟器 MCP Server（供 CatPaw 调用）。

能力：
  - 查询/启动/关闭/重启 MuMu 实例（mumu-cli）
  - 安装/卸载/启动/关闭应用，列出已安装应用，查看当前前台应用
  - adb 注入：点击、滑动、文本、按键、原始 shell
  - 截图（返回图片内容）、屏幕参数、OCR 文字点击

依赖：mcp 1.9.4（独立 .venv），mumu-cli.exe / adb.exe（MuMu 自带）。
"""
import asyncio
import base64
import json
import os
import re
import shlex
import subprocess
import tempfile
import time

from mcp.server.fastmcp import FastMCP, Image

# ---------------------------------------------------------------- 配置

MUMU_NX = os.environ.get("MUMU_NX_ROOT", r"D:\Program Files\Netease\MuMu\nx_main")
MUMU_CLI = os.environ.get("MUMU_CLI", os.path.join(MUMU_NX, "mumu-cli.exe"))
MUMU_ADB = os.environ.get("MUMU_ADB", os.path.join(MUMU_NX, "adb.exe"))
DEFAULT_VM = int(os.environ.get("MUMU_DEFAULT_VM", "1"))
GLOBAL_PY = os.environ.get(
    "MUMU_GLOBAL_PY", r"D:\pyenv-win-master\pyenv-win\versions\3.12.0\python.exe"
)
OCR_HELPER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "ocr_helper.py")

BASE_PORT = 16384          # MuMu 实例默认 adb 端口基址
PORT_STEP = 32             # 多开依次 +32（16384, 16416, 16448 ...）

KEYEVENTS = {
    "go_back": 4, "back": 4,
    "go_home": 3, "home": 3,
    "go_task": 187, "recents": 187,
    "key_delete": 67, "delete": 67,
    "key_enter": 66, "enter": 66,
    "key_space": 62, "space": 62,
    "volume_up": 25, "volume_down": 24, "volume_mute": 164,
    "power": 26, "menu": 82,
}

mcp = FastMCP("mumu")


# ---------------------------------------------------------------- 基础工具

def run(cmd, timeout=60):
    """同步执行命令，返回 (returncode, stdout+stderr 合并文本)。"""
    try:
        p = subprocess.run(
            cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=timeout,
            encoding="utf-8",
            errors="replace",
        )
        return p.returncode, (p.stdout or "")
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout or ""
        if isinstance(out, bytes):
            out = out.decode("utf-8", "replace")
        return -1, "[timeout after %ss]\n%s" % (timeout, out)
    except Exception as exc:  # noqa: BLE001
        return -2, "[error] %s" % exc


def adb_devices():
    """返回当前在线的 adb 设备序列号列表。"""
    _, out = run([MUMU_ADB, "devices"], 10)
    devs = []
    for line in out.splitlines()[1:]:
        line = line.strip()
        if not line or line.startswith("*"):
            continue
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "device":
            devs.append(parts[0])
    return devs


def device_for(vmindex: int) -> str:
    return "127.0.0.1:%d" % (BASE_PORT + PORT_STEP * (vmindex or 0))


_device_cache: dict[int, str] = {}


def ensure_device(vmindex: int) -> str:
    """解析 vmindex 对应的 adb 设备；必要时 connect。"""
    cached = _device_cache.get(vmindex)
    if cached and cached in adb_devices():
        return cached
    want = device_for(vmindex)
    run([MUMU_ADB, "connect", want], 8)
    devs = adb_devices()
    if want in devs:
        _device_cache[vmindex] = want
        return want
    if len(devs) == 1:
        _device_cache[vmindex] = devs[0]
        return devs[0]
    # 兜底：依次尝试所有候选端口
    for i in range(8):
        port = BASE_PORT + PORT_STEP * i
        serial = "127.0.0.1:%d" % port
        if serial in devs:
            continue
        run([MUMU_ADB, "connect", serial], 6)
        devs = adb_devices()
    if want in devs:
        _device_cache[vmindex] = want
        return want
    if len(devs) == 1:
        _device_cache[vmindex] = devs[0]
        return devs[0]
    raise RuntimeError(
        "no online adb device for vmindex=%s (want %s, online=%s)"
        % (vmindex, want, devs)
    )


async def _call(cmd, timeout=60):
    return await asyncio.to_thread(run, cmd, timeout)


async def adb_shell(vmindex: int, shell_cmd: str, timeout=30) -> str:
    dev = await asyncio.to_thread(ensure_device, vmindex)
    rc, out = await _call([MUMU_ADB, "-s", dev, "shell", shell_cmd], timeout)
    if rc != 0:
        raise RuntimeError("adb shell %r failed (%s): %s" % (shell_cmd, rc, out.strip()[:400]))
    return out


async def capture_png(vmindex: int) -> bytes:
    dev = await asyncio.to_thread(ensure_device, vmindex)

    def _snap():
        p = subprocess.run(
            [MUMU_ADB, "-s", dev, "exec-out", "screencap", "-p"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=60,
        )
        if p.returncode != 0:
            raise RuntimeError(
                "screencap failed (%s): %s"
                % (p.returncode, p.stderr.decode("utf-8", "replace")[:300])
            )
        return p.stdout  # type: ignore[return-value]

    return await asyncio.to_thread(_snap)


async def wait_boot(vmindex: int, timeout_s: int = 240) -> str:
    want = device_for(vmindex)
    deadline = time.time() + timeout_s
    last = ""
    while time.time() < deadline:
        await _call([MUMU_ADB, "connect", want], 8)
        rc, out = await _call(
            [MUMU_ADB, "-s", want, "shell", "getprop sys.boot_completed"], 8
        )
        last = out.strip()
        if rc == 0 and last == "1":
            await asyncio.sleep(2)
            if vmindex not in _device_cache:
                _device_cache[vmindex] = want
            return "boot completed (%s)" % want
        await asyncio.sleep(3)
    raise RuntimeError("emu vmindex=%s not booted within %ss (last=%r)" % (vmindex, timeout_s, last))


async def cli(args, timeout=120) -> str:
    cmd = [MUMU_CLI] + list(args)
    rc, out = await _call(cmd, timeout)
    if rc != 0:
        raise RuntimeError("mumu-cli %s failed (%s): %s" % (args, rc, out.strip()[:400]))
    return out.strip()


# ---------------------------------------------------------------- MCP 工具

@mcp.tool()
async def mumu_instances() -> str:
    """列出所有 MuMu 多开实例及运行状态。"""
    try:
        out = await cli(["info", "--vmindex", "all"], 20)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc
    try:
        data = json.loads(out)
    except Exception:  # noqa: BLE001
        return out
    lines = []
    for key, v in data.items():
        if not isinstance(v, dict):
            continue
        lines.append(
            "[%s] %s android=%s started=%s proc=%s err=%s"
            % (
                key,
                v.get("name"),
                v.get("android_version"),
                v.get("is_android_started"),
                v.get("is_process_started"),
                v.get("error_code"),
            )
        )
    return "\n".join(lines) + "\n\nraw: " + out


@mcp.tool()
async def mumu_launch(vmindex: int = DEFAULT_VM, wait: bool = True, timeout_s: int = 240) -> str:
    """启动 MuMu 实例（vmindex: 0=安卓15, 1=安卓12；wait=True 等待开机完成）。"""
    try:
        out = await cli(["control", "--vmindex", str(vmindex), "launch"], 180)
        msg = "launch vmindex=%d rc ok\n%s" % (vmindex, out)
        if wait:
            msg += "\n" + await wait_boot(vmindex, timeout_s)
        return msg
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_shutdown(vmindex: int = DEFAULT_VM) -> str:
    """关闭 MuMu 实例。"""
    try:
        return "shutdown vmindex=%d\n%s" % (
            vmindex,
            await cli(["control", "--vmindex", str(vmindex), "shutdown"], 120),
        )
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_restart(vmindex: int = DEFAULT_VM, wait: bool = True, timeout_s: int = 240) -> str:
    """重启 MuMu 实例。"""
    try:
        out = await cli(["control", "--vmindex", str(vmindex), "restart"], 180)
        msg = "restart vmindex=%d rc ok\n%s" % (vmindex, out)
        if wait:
            msg += "\n" + await wait_boot(vmindex, timeout_s)
        return msg
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_show_window(vmindex: int = DEFAULT_VM) -> str:
    """显示实例窗口。"""
    try:
        return await cli(["control", "--vmindex", str(vmindex), "show_window"], 60)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_hide_window(vmindex: int = DEFAULT_VM) -> str:
    """隐藏实例窗口。"""
    try:
        return await cli(["control", "--vmindex", str(vmindex), "hide_window"], 60)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_install_apk(apk: str, vmindex: int = DEFAULT_VM) -> str:
    """安装 apk（支持 .apk/.apks/.xapk），路径带中文/空格时用引号。"""
    if not os.path.exists(apk):
        return "ERROR: apk not found: %s" % apk
    try:
        return "install %s -> vmindex=%d\n%s" % (
            apk,
            vmindex,
            await cli(
                ["control", "--vmindex", str(vmindex), "app", "install", "--apk", apk],
                600,
            ),
        )
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_uninstall_app(package: str, vmindex: int = DEFAULT_VM) -> str:
    """卸载应用。"""
    try:
        return "uninstall %s -> vmindex=%d\n%s" % (
            package,
            vmindex,
            await cli(
                ["control", "--vmindex", str(vmindex), "app", "uninstall", "--package", package],
                180,
            ),
        )
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_launch_app(package: str = "", vmindex: int = DEFAULT_VM) -> str:
    """启动应用；package 为空则回到 MuMu 桌面。"""
    try:
        if package:
            return await cli(
                ["control", "--vmindex", str(vmindex), "app", "launch", "--package", package],
                60,
            )
        return await cli(["control", "--vmindex", str(vmindex), "launch"], 60)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_close_app(package: str, vmindex: int = DEFAULT_VM) -> str:
    """强制关闭应用。"""
    try:
        return await cli(
            ["control", "--vmindex", str(vmindex), "app", "close", "--package", package],
            60,
        )
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_list_apps(system: bool = False, vmindex: int = DEFAULT_VM) -> str:
    """列出已安装应用包名（system=True 含系统应用）。"""
    try:
        out = await adb_shell(
            vmindex, "pm list packages" + ("" if system else " -3"), 60
        )
        return out.strip() or "(no apps)"
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_current_app(vmindex: int = DEFAULT_VM) -> str:
    """查看当前前台应用/Activity。"""
    try:
        a = await adb_shell(
            vmindex, "dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'", 20
        )
        b = await adb_shell(
            vmindex, "dumpsys activity activities | grep -E 'ResumedActivity|topResumedActivity'", 20
        )
        return (a.strip() + "\n" + b.strip()).strip() or "(unknown)"
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_screen_size(vmindex: int = DEFAULT_VM) -> str:
    """屏幕物理分辨率与 DPI（点击坐标以此为准）。"""
    try:
        size = await adb_shell(vmindex, "wm size", 15)
        density = await adb_shell(vmindex, "wm density", 15)
        return size.strip() + "\n" + density.strip()
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_screenshot(vmindex: int = DEFAULT_VM) -> Image:
    """截图（返回 PNG 图片，可直接查看画面）。"""
    try:
        png = await capture_png(vmindex)
        return Image(data=png, format="png")
    except Exception as exc:  # noqa: BLE001
        raise RuntimeError("screenshot failed: %s" % exc)


@mcp.tool()
async def mumu_tap(x: int, y: int, vmindex: int = DEFAULT_VM) -> str:
    """点击屏幕坐标。"""
    try:
        await adb_shell(vmindex, "input tap %d %d" % (x, y), 15)
        return "tap (%d,%d) ok" % (x, y)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_swipe(x1: int, y1: int, x2: int, y2: int, duration_ms: int = 300, vmindex: int = DEFAULT_VM) -> str:
    """滑动。"""
    try:
        await adb_shell(
            vmindex,
            "input swipe %d %d %d %d %d" % (x1, y1, x2, y2, max(0, duration_ms)),
            20,
        )
        return "swipe (%d,%d)->(%d,%d) %dms ok" % (x1, y1, x2, y2, duration_ms)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_text(text: str, vmindex: int = DEFAULT_VM) -> str:
    """输入文本（仅 ASCII；空格自动转义；中文请用 mumu_tap_text 或剪贴板）。"""
    try:
        await adb_shell(vmindex, "input text '%s'" % text.replace(" ", "%s"), 15)
        return "text %r ok" % text
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_key(name: str, vmindex: int = DEFAULT_VM) -> str:
    """按键：go_back/go_home/go_task/key_delete/key_enter/key_space/volume_up/volume_down/power/menu。"""
    code = KEYEVENTS.get(name)
    if code is None:
        try:
            code = int(name)
        except ValueError:
            return "ERROR: unknown key %r; known: %s" % (name, ", ".join(sorted(KEYEVENTS)))
    try:
        await adb_shell(vmindex, "input keyevent %d" % code, 15)
        return "key %s(%d) ok" % (name, code)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_adb(cmd: str, vmindex: int = DEFAULT_VM, timeout_s: int = 60) -> str:
    """执行任意 adb shell 命令（如 mumu_adb "ps -A | grep game"）。"""
    try:
        out = await adb_shell(vmindex, cmd, timeout_s)
        return out.rstrip() or "(no output)"
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


@mcp.tool()
async def mumu_ocr(vmindex: int = DEFAULT_VM) -> str:
    """识别屏幕文字，返回 JSON 列表 [{cx,cy,text,conf}]。"""
    try:
        png = await capture_png(vmindex)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: screenshot: %s" % exc
    tmpdir = tempfile.mkdtemp(prefix="mumu_ocr_")
    path = os.path.join(tmpdir, "shot.png")
    with open(path, "wb") as f:
        f.write(png)
    rc, out = await asyncio.to_thread(run, [GLOBAL_PY, OCR_HELPER, path], 90)
    try:
        os.remove(path)
        os.rmdir(tmpdir)
    except OSError:
        pass
    if rc != 0:
        return "ERROR: ocr failed (%s): %s" % (rc, out.strip()[:400])
    try:
        items = json.loads(out)
    except Exception:  # noqa: BLE001
        return "ERROR: ocr bad output: %s" % out[:400]
    return json.dumps(items, ensure_ascii=False)


@mcp.tool()
async def mumu_tap_text(pattern: str, n: int = 1, conf: float = 0.4, vmindex: int = DEFAULT_VM) -> str:
    """按 OCR 匹配文字点击：pattern 支持正则，n 为第 n 个匹配（默认 1）。"""
    raw = await mumu_ocr(vmindex)
    if raw.startswith("ERROR:"):
        return raw
    try:
        items = json.loads(raw)
    except Exception:  # noqa: BLE001
        return "ERROR: ocr bad output: %s" % raw[:400]
    hits = [it for it in items if re.search(pattern, str(it.get("text", ""))) and it.get("conf", 0) >= conf]
    if not hits:
        return "NO MATCH for %r; recognized: %s" % (
            pattern,
            json.dumps(items, ensure_ascii=False)[:800],
        )
    idx = min(max(1, n), len(hits)) - 1
    hit = hits[idx]
    cx, cy = int(hit["cx"]), int(hit["cy"])
    err = await mumu_tap(cx, cy, vmindex)
    if err.startswith("ERROR:"):
        return err
    return "tap #%d (%d,%d) %r conf=%.2f" % (idx + 1, cx, cy, hit.get("text"), hit.get("conf", 0))


@mcp.tool()
async def mumu_console(args: str, timeout_s: int = 120) -> str:
    """执行任意 mumu-cli 命令（如 mumu_console "setting --vmindex 1 --key av --value 1"）。"""
    try:
        return await cli(shlex.split(args), timeout_s)
    except Exception as exc:  # noqa: BLE001
        return "ERROR: %s" % exc


if __name__ == "__main__":
    mcp.run()
