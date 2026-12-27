"""Draws the app icon and writes assets/icon.png, icon.icns and icon.ico. Needs Pillow."""
from pathlib import Path
from PIL import Image, ImageDraw
A = Path(__file__).resolve().parent.parent / "assets"
N = 2048
im = Image.new("RGBA", (N, N)); d = ImageDraw.Draw(im)
d.rounded_rectangle((180, 180, N - 180, N - 180), 380, fill=(15, 42, 36))
# A plate dipping towards the load.
d.polygon([(480, 960), (1560, 840), (1700, 1330), (350, 1330)], fill=(9, 29, 25))
d.polygon([(500, 900), (1530, 900), (1680, 1290), (370, 1220)], fill=(214, 222, 202))
d.polygon([(370, 1220), (1680, 1290), (1680, 1370), (370, 1300)], fill=(120, 146, 130))
for r, c in ((330, (229, 190, 110)), (225, (236, 180, 78)), (120, (240, 178, 62))):
    d.ellipse((1160 - r, 1085 - r * .42, 1160 + r, 1085 + r * .42), fill=c)
d.ellipse((960, 640, 1360, 1110), fill=(242, 110, 80))
im = im.resize((1024, 1024), Image.LANCZOS)
im.resize((256, 256), Image.LANCZOS).save(A / "icon.png")
im.save(A / "icon.icns"); im.save(A / "icon.ico", sizes=[(s, s) for s in (16, 32, 48, 64, 128, 256)])
