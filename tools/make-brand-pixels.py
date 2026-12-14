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
mono_indexes = bytearray(len(icons))
light_atlas = bytearray()
white_tiles = []
sprite = Image.new("RGBA", (size * len(icons), size))


def append_native(atlas, tile):
    for r, g, b, alpha in iter_unpack("BBBB", tile.tobytes()):
        atlas.extend(((b * alpha + 127) // 255, (g * alpha + 127) // 255, (r * alpha + 127) // 255, alpha))


for index, path in enumerate(icons):
    with Image.open(path) as source:
        pixels = source.convert("RGBA")
    opaque = [(r, g, b) for r, g, b, alpha in iter_unpack("BBBB", pixels.tobytes()) if alpha >= 200]
    white_art = (
        opaque
        and sum(0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in opaque) / len(opaque) > 200
        and sum(max(rgb) - min(rgb) for rgb in opaque) / len(opaque) < 12
    )
    pixels.thumbnail((size, size), Image.Resampling.LANCZOS)
    tile = Image.new("RGBA", (size, size))
    tile.paste(pixels, ((size - pixels.width) // 2, (size - pixels.height) // 2))
    settings_tile = tile
    if white_art:
        settings_tile = Image.new("RGBA", tile.size, "#16233a")
        settings_tile.putalpha(tile.getchannel("A"))
        white_tiles.append(tile)
        mono_indexes[index] = len(white_tiles)
        append_native(light_atlas, settings_tile)
    sprite.paste(settings_tile, (index * size, 0))
    append_native(atlas, tile)

(root / "assets/brand-pixels.bin").write_bytes(atlas)
(root / "assets/brand-pixels-ink.bin").write_bytes(mono_indexes + bytes(-len(icons) % 4) + light_atlas)
sprite.save(root / "assets/settings-brands.png", optimize=True)
dark_sprite = Image.new("RGBA", (size * len(white_tiles), size))
for index, tile in enumerate(white_tiles):
    dark_sprite.paste(tile, (index * size, 0))
dark_sprite.save(root / "assets/settings-brands-white.png", optimize=True)
