import urllib.request, sys
url = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:8090/paymentServer?r=LoginInfoList&userid=1&lang=zh&base_version=0.2.30&platform=android"
print(urllib.request.urlopen(url, timeout=5).read().decode())
