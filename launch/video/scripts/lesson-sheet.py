"""lesson-sheet.py out.jpg fps frame.jpeg...: finished frames on one sheet, each with its second."""
import os, sys
from PIL import Image, ImageDraw, ImageFont
out, fps, files = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
cols, w = 3, 960
h = w * 9 // 16
rows = (len(files) + cols - 1) // cols
S = Image.new('RGB', (cols * (w + 10) + 10, rows * (h + 34) + 10), '#777')
d = ImageDraw.Draw(S)
try: font = ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', 20)
except OSError: font = ImageFont.load_default()
for i, f in enumerate(files):
    x, y = 10 + (i % cols) * (w + 10), 6 + (i // cols) * (h + 34)
    n = int(os.path.basename(f).split('.')[0])
    d.text((x, y), f'{n / fps:.1f} s', fill='white', font=font)
    S.paste(Image.open(f).convert('RGB').resize((w, h), Image.LANCZOS), (x, y + 26))
S.save(out, quality=88)
