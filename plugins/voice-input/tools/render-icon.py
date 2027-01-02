"""Export the Voice Input icon to PNG and ICO. Requires Pillow for development only."""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
S = 16
SIZE = 56 * S

def point(x, y):
    return round(x * S), round(y * S)

def box(l, t, r, b):
    return (*point(l, t), *point(r, b))

def gradient(top, bottom):
    im = Image.new("RGB", (SIZE, SIZE))
    d = ImageDraw.Draw(im)
    for y in range(SIZE):
        t = y / (SIZE - 1)
        c = tuple(round(a + (b - a) * t) for a, b in zip(top, bottom))
        d.line((0, y, SIZE, y), fill=c)
    return im

def icon():
    body = gradient((105, 150, 247), (56, 61, 162)).convert("RGBA")
    mask = Image.new("L", body.size)
    ImageDraw.Draw(mask).ellipse(box(1, 1, 55, 55), fill=255)
    body.putalpha(mask)
    sheen = Image.new("RGBA", body.size)
    sd = ImageDraw.Draw(sheen)
    for y in range(24 * S):
        alpha = round(76 * (1 - y / (24 * S)))
        sd.line((0, y, SIZE, y), fill=(178, 213, 255, alpha))
    sheen.putalpha(Image.frombytes("L", body.size, bytes(
        min(a, b) for a, b in zip(sheen.getchannel("A").tobytes(), mask.tobytes())
    )))
    body = Image.alpha_composite(body, sheen)
    d = ImageDraw.Draw(body)
    d.ellipse(box(1.6, 1.6, 54.4, 54.4), outline=(150, 187, 255, 255), width=round(1.2 * S))
    d.rounded_rectangle(box(23.8, 14.8, 32.2, 31.2), radius=round(4.2 * S), fill=(240, 248, 255, 255))
    ink = (234, 244, 255, 255)
    width = round(2.3 * S)
    d.arc(box(19, 16, 37, 34), 0, 180, fill=ink, width=width)
    for coords in [(19, 22, 19, 25), (37, 22, 37, 25), (28, 34, 28, 38), (24, 38, 32, 38)]:
        a, b = point(*coords[:2]), point(*coords[2:])
        d.line((a, b), fill=ink, width=width)
        r = 1.15 * S
        for x, y in (a, b):
            d.ellipse((x-r, y-r, x+r, y+r), fill=ink)
    return body

source = icon()
source.resize((256, 256), Image.Resampling.LANCZOS).save(ROOT / "app.png")
source.resize((256, 256), Image.Resampling.LANCZOS).save(
    ROOT / "app.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)]
)
