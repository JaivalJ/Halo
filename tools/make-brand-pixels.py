"""Rebuild the desktop and Settings logo atlases after replacing a brand PNG."""

from pathlib import Path
import re
from struct import iter_unpack

from PIL import Image

root = Path(__file__).resolve().parent.parent
brands = (root / "src/providers/brands.rs").read_text(encoding="utf-8")
size = int(re.search(r"const NATIVE_SIZE: i32 = (\d+)", brands).group(1))
icons = [root / "assets/muse-icon.png"]
icons.extend(root / "assets/brands" / (name + ".png") for name in re.findall(r'brand!\("([^"]+)"\)', brands))

atlas = bytearray()
sprite = Image.new("RGBA", (size * len(icons), size))
for index, path in enumerate(icons):
    with Image.open(path) as source:
        pixels = source.convert("RGBA")
    pixels.thumbnail((size, size), Image.Resampling.LANCZOS)
    tile = Image.new("RGBA", (size, size))
    tile.paste(pixels, ((size - pixels.width) // 2, (size - pixels.height) // 2))
    sprite.paste(tile, (index * size, 0))
    for r, g, b, alpha in iter_unpack("BBBB", tile.tobytes()):
        atlas.extend(((b * alpha + 127) // 255, (g * alpha + 127) // 255, (r * alpha + 127) // 255, alpha))

(root / "assets/brand-pixels.bin").write_bytes(atlas)
sprite.save(root / "assets/settings-brands.png", optimize=True)
