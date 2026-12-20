"""Génère l'icône de SaveManager : assets/icon.ico (icône de l'exe, intégrée
par build.rs), icon-128.rgba (icône de fenêtre) et icon-preview.png.
Usage : python tools/make_icon.py   (nécessite Pillow)"""
import io, math, os, struct
from PIL import Image, ImageDraw, ImageFont, ImageChops

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "assets")
S = 1024  # rendu à grande taille puis réduit

def lerp(a, b, t): return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))
def ramp(stops, t):
    for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
        if t <= t1: return lerp(c0, c1, (t - t0) / (t1 - t0))
    return stops[-1][1]

SKY = [(0, (24, 8, 58)), (0.45, (112, 20, 112)), (0.78, (232, 52, 120)), (1, (255, 140, 60))]
img = Image.new("RGB", (S, S))
px = img.load()
for y in range(S):
    c = ramp(SKY, y / S)
    for x in range(S): px[x, y] = c

d = ImageDraw.Draw(img)
# Soleil : dégradé vertical jaune -> rose, rayé.
cx, cy, r = S // 2, int(S * 0.52), int(S * 0.33)
sun = Image.new("RGB", (S, S))
sp = sun.load()
for y in range(cy - r, cy + r + 1):
    c = lerp((255, 214, 64), (255, 52, 140), (y - (cy - r)) / (2 * r))
    for x in range(S): sp[x, y] = c
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).ellipse((cx - r, cy - r, cx + r, cy + r), fill=255)
md = ImageDraw.Draw(mask)
for k in range(6):  # bandes qui "coupent" le soleil
    y = cy + int(r * (0.08 + 0.15 * k)); h = int(S * (0.008 + 0.0105 * k))
    md.rectangle((0, y, S, y + h), fill=0)
img.paste(sun, (0, 0), mask)

# Sol : plan sombre + horizon néon + quelques lignes de fuite.
hz = int(S * 0.74)
d.rectangle((0, hz, S, S), fill=(18, 6, 40))
for i in range(-6, 7):
    d.line((cx + i * 40, hz, cx + i * 170, S), fill=(255, 61, 139), width=7)
for j in range(1, 5):
    y = hz + int((S - hz) * (j / 4) ** 1.8)
    d.line((0, y, S, y), fill=(255, 61, 139), width=6)
d.rectangle((0, hz - 7, S, hz + 6), fill=(255, 150, 70))

# « VI » sur le soleil.
font = ImageFont.truetype(os.path.join(ASSETS, "Anton-Regular.ttf"), 330)
tw = d.textlength("VI", font=font)
tx, ty = (S - tw) / 2, cy - 250
d.text((tx + 10, ty + 12), "VI", font=font, fill=(40, 8, 70))
d.text((tx, ty), "VI", font=font, fill=(255, 255, 255))

# Coins arrondis + liseré clair.
rad = int(S * 0.22)
round_mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(round_mask).rounded_rectangle((0, 0, S - 1, S - 1), rad, fill=255)
out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
out.paste(img, (0, 0), round_mask)
edge = Image.new("L", (S, S), 0)
ImageDraw.Draw(edge).rounded_rectangle((6, 6, S - 7, S - 7), rad - 6, outline=255, width=8)
edge = ImageChops.multiply(edge, round_mask)
out.paste(Image.new("RGBA", (S, S), (255, 255, 255, 70)), (0, 0), edge)

sizes = [16, 24, 32, 48, 64, 128, 256]
icons = {n: out.resize((n, n), Image.LANCZOS) for n in sizes}
out.resize((512, 512), Image.LANCZOS).save(os.path.join(ASSETS, "icon-preview.png"))
open(os.path.join(ASSETS, "icon-128.rgba"), "wb").write(icons[128].tobytes())

# .ico (PNG dans chaque entrée : accepté depuis Vista).
def png_bytes(im):
    b = io.BytesIO(); im.save(b, "PNG"); return b.getvalue()
def dib_bytes(im):
    n = im.width
    px = im.tobytes("raw", "BGRA")
    rows = [px[i * n * 4:(i + 1) * n * 4] for i in range(n)][::-1]
    xor = b"".join(rows)
    and_row = ((n + 31) // 32) * 4
    andmask = b"\0" * (and_row * n)
    hdr = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(xor) + len(andmask), 0, 0, 0, 0)
    return hdr + xor + andmask

with open(os.path.join(ASSETS, "icon.ico"), "wb") as f:
    datas = [png_bytes(icons[n]) for n in sizes]
    f.write(struct.pack("<HHH", 0, 1, len(sizes)))
    off = 6 + 16 * len(sizes)
    for n, dta in zip(sizes, datas):
        f.write(struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(dta), off)); off += len(dta)
    for dta in datas: f.write(dta)
print("ok")
