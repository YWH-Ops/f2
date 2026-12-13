"""Crop a region of a PNG screenshot and upscale it for OCR viewing."""
import sys
from PIL import Image

def main(src, x1, y1, x2, y2, dst, scale=2):
    img = Image.open(src)
    crop = img.crop((x1, y1, x2, y2))
    if scale != 1:
        crop = crop.resize((crop.width * scale, crop.height * scale), Image.LANCZOS)
    crop.save(dst)
    print(f"saved {dst} from ({x1},{y1})-({x2},{y2}) size {crop.size}")

if __name__ == "__main__":
    src, x1, y1, x2, y2, dst = sys.argv[1], *map(int, sys.argv[2:6]), sys.argv[6]
    scale = int(sys.argv[7]) if len(sys.argv) > 7 else 2
    main(src, x1, y1, x2, y2, dst, scale)
