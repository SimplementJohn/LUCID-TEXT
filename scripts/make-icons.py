"""Makes every icon of the program from crates/app/assets/icon/logo.png. Needs Pillow.

Usage: python scripts/make-icons.py
"""

from pathlib import Path

from PIL import Image

ICONS = Path(__file__).resolve().parent.parent / "crates/app/assets/icon"


def tile(picture: Image.Image, shape: Image.Image) -> Image.Image:
    """The picture in the shape of the logo, without the empty room around it."""
    result = picture.convert("RGBA")
    result.putalpha(shape)
    return result.crop(shape.getbbox())


def main() -> None:
    logo = Image.open(ICONS / "logo.png").convert("RGBA")
    shape, source = logo.getchannel("A"), logo.convert("RGB")
    whole = tile(source, shape)

    # The whole logo at every size: a letter alone in the taskbar was taken for another logo.
    def at(size: int) -> Image.Image:
        return whole.resize((size, size), Image.LANCZOS)

    for size in (256, 512):
        at(size).save(ICONS / f"lucid-text-{size}.png", optimize=True)
    sizes = [256, 128, 64, 48, 40, 32, 24, 20, 16]
    images = [at(size) for size in sizes]
    images[0].save(
        ICONS / "lucid-text.ico", sizes=[(size, size) for size in sizes], append_images=images[1:]
    )


if __name__ == "__main__":
    main()
