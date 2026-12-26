"""Vẽ icon Terminarus. Chạy lại: python assets/make_icon.py (cần Pillow)."""
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = Path(__file__).parent
S = 4096  # vẽ lớn rồi thu nhỏ cho mịn


def u(v):
    """Toạ độ trên lưới 1024."""
    return int(v * S / 1024)


def rounded(box, radius):
    m = Image.new("L", (S, S), 0)
    ImageDraw.Draw(m).rounded_rectangle([u(v) for v in box], u(radius), fill=255)
    return m


def vertical(top, bottom):
    g = Image.new("RGBA", (1, 256))
    for y in range(256):
        t = y / 255
        g.putpixel((0, y), tuple(int(a + (b - a) * t) for a, b in zip(top, bottom)))
    return g.resize((S, S), Image.BILINEAR)


def paint(canvas, mask, fill):
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    layer.paste(fill if isinstance(fill, Image.Image) else Image.new("RGBA", (S, S), fill), (0, 0))
    layer.putalpha(ImageChops.multiply(layer.getchannel("A"), mask))
    canvas.alpha_composite(layer)


def glow(canvas, mask, color, radius, strength):
    soft = mask.filter(ImageFilter.GaussianBlur(u(radius))).point(lambda a: int(a * strength))
    paint(canvas, soft, color)


def stroke(points, width):
    """Nét dày đầu tròn."""
    m = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(m)
    pts = [(u(x), u(y)) for x, y in points]
    d.line(pts, fill=255, width=u(width), joint="curve")
    r = u(width) / 2
    for x, y in pts:
        d.ellipse([x - r, y - r, x + r, y + r], fill=255)
    return m


icon = Image.new("RGBA", (S, S), (0, 0, 0, 0))
BOX, R = (64, 64, 960, 960), 208
body = rounded(BOX, R)

# thân: xanh đêm, có hai quầng màu nằm dưới lớp kính
paint(icon, body, vertical((52, 62, 92, 255), (11, 13, 20, 255)))
for center, color, size in [((250, 220), (105, 140, 255), 300), ((820, 850), (255, 150, 70), 320)]:
    blob = Image.new("L", (S, S), 0)
    ImageDraw.Draw(blob).ellipse([u(center[0] - size / 2), u(center[1] - size / 2),
                                  u(center[0] + size / 2), u(center[1] + size / 2)], fill=255)
    soft = blob.filter(ImageFilter.GaussianBlur(u(110)))
    paint(icon, ImageChops.multiply(soft, body).point(lambda a: int(a * 0.55)), color + (255,))

# mảng bóng phía trên, tắt dần về giữa
fade_col = Image.new("L", (1, 1024), 0)
for y in range(92, 520):
    fade_col.putpixel((0, y), int(52 * (1 - (y - 92) / 428) ** 1.4))
gloss = ImageChops.multiply(rounded((92, 82, 932, 560), 190), fade_col.resize((S, S), Image.BILINEAR))
paint(icon, gloss, (255, 255, 255, 255))

# dấu nhắc và con trỏ
chevron = stroke([(262, 328), (478, 512), (262, 696)], 108)
cursor = rounded((536, 642, 794, 750), 54)
for mask, top, bottom in [(chevron, (255, 214, 138, 255), (240, 160, 72, 255)),
                          (cursor, (255, 255, 255, 255), (206, 214, 232, 255))]:
    shadow = ImageChops.offset(mask, 0, u(18))
    glow(icon, shadow, (0, 0, 0, 255), 18, 0.55)
    glow(icon, mask, top, 34, 0.35)
    paint(icon, mask, vertical(top, bottom))

# viền kính: sáng ở mép trên, mờ dần
rim = ImageChops.subtract(body, rounded((72, 72, 952, 952), R - 8))
fade = vertical((190, 0, 0, 255), (40, 0, 0, 255)).getchannel("R")
paint(icon, ImageChops.multiply(rim, fade), (255, 255, 255, 255))

big = icon.resize((1024, 1024), Image.LANCZOS)
big.save(HERE / "terminarus.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
big.save(HERE / "terminarus.ico", sizes=[(s, s) for s in sizes])
big.save(HERE / "terminarus.icns")
# điểm ảnh RGBA thô cho cửa sổ trên Linux, khỏi cần thư viện giải mã PNG
(HERE / "icon-128.rgba").write_bytes(big.resize((128, 128), Image.LANCZOS).tobytes())

# bảng xem trước ở các cỡ nhỏ, trên nền sáng và tối
sheet = Image.new("RGBA", (900, 640), (236, 237, 240, 255))
ImageDraw.Draw(sheet).rectangle([0, 500, 900, 640], fill=(28, 30, 36, 255))
sheet.alpha_composite(big.resize((460, 460), Image.LANCZOS), (220, 20))
for y in (516, 0):
    x = 240
    for s in (16, 24, 32, 48, 64, 96):
        if y:
            sheet.alpha_composite(big.resize((s, s), Image.LANCZOS), (x, y + (96 - s) // 2))
        x += s + 40
import sys
if len(sys.argv) > 1:
    sheet.save(sys.argv[1])
