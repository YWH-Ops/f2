import zipfile

zf = zipfile.ZipFile(r"E:\f2\fanby\_peek\installed_now.apk")
name = "assets/resourceclient_encrypt/1a22d49db891/5atP0l88Qie9z4462911048d121114EB47748W08l4H6.jsc"
data = zf.read(name)
for nd in ["雇佣兵", "全部", "阵营", "技能", "Mercenary", "PERSONAL", "MYSTERY"]:
    print("---", nd)
    for enc in ["utf-8", "utf-16-le", "utf-16-be", "gbk"]:
        c = data.count(nd.encode(enc))
        if c:
            print("   ", enc, c)
