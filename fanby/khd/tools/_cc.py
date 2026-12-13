from PIL import Image
im=Image.open(r"E:\f2\fanby\khd\docs\shots\hud\MainHUD.png")
im.crop((0,860,700,1080)).resize((1050,330),Image.LANCZOS).save(r"E:\f2\fanby\khd\docs\shots\hud\_chat.png")
print("ok")
