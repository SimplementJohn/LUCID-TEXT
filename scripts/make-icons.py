"""Makes every icon of the program from crates/app/assets/icon/logo.png. Needs Pillow.

Usage: python scripts/make-icons.py
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ICONS = Path(__file__).resolve().parent.parent / "crates/app/assets/icon"
# The word under the letter cannot be read below this size.
WITH_WORD_FROM = 40
WORD = (110, 806, 915, 955)
# The letter alone, larger, for the small sizes.
LETTER = (165, 180, 860, 845)


def tile(picture: Image.Image, shape: Image.Image) -> Image.Image:
    """The picture in the shape of the logo, without the empty room around it."""
    result = picture.convert("RGBA")
    result.putalpha(shape)
    return result.crop(shape.getbbox())


def without_word(source: Image.Image) -> Image.Image:
    """The tile with a larger letter and no word."""
    left, top, right, bottom = WORD
    clean = source.copy()
    # The ground is a vertical gradient there: the columns beside the word have it too, above the round corners.
    for y in range(top, bottom):
        clean.paste(source.getpixel((930, min(y, 870))), (left, y, right, y + 1))
    letter = clean.crop(LETTER)
    # The glow must end softly on the ground around it.
    mask = Image.new("L", letter.size)
    ImageDraw.Draw(mask).rectangle((24, 24, letter.width - 24, letter.height - 24), fill=255)
    mask = mask.filter(ImageFilter.GaussianBlur(10))
    size = (round(letter.width * 1.24), round(letter.height * 1.24))
    ground = clean.copy()
    draw = ImageDraw.Draw(ground)
    for y in range(120, 900):
        draw.line((90, y, 930, y), fill=source.getpixel((90, y)))
    at = ((source.width - size[0]) // 2, (source.height - size[1]) // 2)
    ground.paste(letter.resize(size, Image.LANCZOS), at, mask.resize(size))
    return ground


def main() -> None:
    logo = Image.open(ICONS / "logo.png").convert("RGBA")
    shape, source = logo.getchannel("A"), logo.convert("RGB")
    whole, small = tile(source, shape), tile(without_word(source), shape)

    def at(size: int) -> Image.Image:
        return (whole if size >= WITH_WORD_FROM else small).resize((size, size), Image.LANCZOS)

    for size in (256, 512):
        at(size).save(ICONS / f"lucid-text-{size}.png", optimize=True)
    sizes = [256, 128, 64, 48, 40, 32, 24, 20, 16]
    images = [at(size) for size in sizes]
    images[0].save(
        ICONS / "lucid-text.ico", sizes=[(size, size) for size in sizes], append_images=images[1:]
    )


if __name__ == "__main__":
    main()
