"""OCR 辅助脚本（由 server.py 以全局 python 调用，使用 RapidOCR）。

用法: python ocr_helper.py <image.png>
输出: JSON 数组 [{"cx":..,"cy":..,"text":..,"conf":..}, ...]
"""
import json
import sys


def main():
    if len(sys.argv) < 2:
        print("usage: ocr_helper.py <image>", file=sys.stderr)
        return 2
    from rapidocr_onnxruntime import RapidOCR

    engine = RapidOCR()
    result, _ = engine(sys.argv[1])
    items = []
    for box, text, conf in result or []:
        xs = [p[0] for p in box]
        ys = [p[1] for p in box]
        items.append(
            {
                "cx": (min(xs) + max(xs)) / 2,
                "cy": (min(ys) + max(ys)) / 2,
                "text": text,
                "conf": float(conf),
            }
        )
    print(json.dumps(items, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
