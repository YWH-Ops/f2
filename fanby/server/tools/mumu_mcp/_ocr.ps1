param([int]$vm = 1)
$adb = "D:\Program Files\Netease\MuMu\nx_main\adb.exe"
$py  = "D:\pyenv-win-master\pyenv-win\versions\3.12.0\python.exe"
$shot = "e:\f2\fanby\server\tools\mumu_mcp\_shot.png"
$port = 16384 + 32 * $vm
& $adb -s ("127.0.0.1:{0}" -f $port) shell screencap -p /sdcard/shot.png | Out-Null
& $adb -s ("127.0.0.1:{0}" -f $port) pull /sdcard/shot.png $shot | Out-Null
& $py "e:\f2\fanby\server\tools\mumu_mcp\ocr_helper.py" $shot
