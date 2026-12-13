import sys
from pngcrop import read_png

src = sys.argv[1]
x0, y0, x1, y1 = (int(v) for v in sys.argv[2:6])
w, h, ch, pix = read_png(src)
stride = w * ch

def lum(x, y):
    i = y * stride + x * ch
    return (pix[i] + pix[i+1] + pix[i+2]) / 3.0

print("== row profile (bright pixel count per y) ==")
for y in range(y0, y1):
    c = 0
    for x in range(x0, x1):
        if lum(x, y) > 190:
            c += 1
    if c > 8:
        print(y, c)
