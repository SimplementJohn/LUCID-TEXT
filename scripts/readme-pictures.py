"""Makes docs/images from pictures of the window: round corners, a shadow, dark and light in one. Needs Pillow.

Usage: python scripts/readme-pictures.py <folder with the pictures>

The pictures are those of --demo=<name>, as <name>.png, and <name>-light.png after a click on the moon. theme-<name>.png is --demo=side with --theme=<name>. The folder t has
the frames of the typing effect, 0000.bmp and so on, and times.txt with the milliseconds of each.
"""

import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

IMAGES = Path(__file__).resolve().parent.parent / "docs/images"
# Windows adds an invisible border around the window.
BORDER = 8
ROOM = 28


def window(path: Path) -> Image.Image:
    picture = Image.open(path).convert("RGB")
    return picture.crop((BORDER, 0, picture.width - BORDER, picture.height - BORDER))


def framed(picture: Image.Image) -> Image.Image:
    """On nothing, so that it fits the light and the dark pages of GitHub."""
    size = (picture.width + 2 * ROOM, picture.height + 2 * ROOM)
    # Drawn larger: Pillow has no smooth corners.
    mask = Image.new("L", (picture.width * 4, picture.height * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, mask.width - 1, mask.height - 1), 40, fill=255)
    mask = mask.resize(picture.size, Image.LANCZOS)
    shade = Image.new("L", size)
    shade.paste(mask.point(lambda value: value * 110 // 255), (ROOM, ROOM + 6))
    result = Image.new("RGBA", size)
    result.putalpha(shade.filter(ImageFilter.GaussianBlur(10)))
    top = Image.new("RGBA", size)
    top.paste(picture, (ROOM, ROOM), mask)
    return Image.alpha_composite(result, top)


def halves(dark: Image.Image, light: Image.Image) -> Image.Image:
    """Dark on the left of a slanted line, light on the right."""
    width, height = dark.size
    middle, slant = width * 0.56, height * 0.14
    line = [(middle + slant, 0), (middle - slant, height)]
    mask = Image.new("L", (width * 2, height * 2))
    shape = [*line, (width, height), (width, 0)]
    ImageDraw.Draw(mask).polygon([(x * 2, y * 2) for x, y in shape], fill=255)
    result = Image.composite(light, dark, mask.resize(dark.size, Image.LANCZOS))
    ImageDraw.Draw(result).line(line, fill=(249, 174, 88), width=3)
    return result


def hero(front: Image.Image, left: Image.Image, right: Image.Image) -> Image.Image:
    size = (1640, 940)
    result = Image.new("RGBA", size)
    for picture, scale, at in ((left, 0.8, (0, 20)), (right, 0.8, (size[0] - 878, 20)), (front, 1, None)):
        picture = framed(picture)
        picture = picture.resize((round(picture.width * scale), round(picture.height * scale)), Image.LANCZOS)
        place = at or ((size[0] - picture.width) // 2, size[1] - picture.height)
        result.alpha_composite(picture, (min(place[0], size[0] - picture.width), place[1]))
    return result


def bands(pictures: list[Image.Image]) -> Image.Image:
    """One window, a slanted band of it for each theme."""
    width, height = pictures[0].size
    slant, result = height * 0.14, pictures[0].copy()
    for index, picture in enumerate(pictures[1:], 1):
        middle = width * index / len(pictures)
        line = [(middle + slant, 0), (middle - slant, height)]
        mask = Image.new("L", (width * 2, height * 2))
        shape = [*line, (width, height), (width, 0)]
        ImageDraw.Draw(mask).polygon([(x * 2, y * 2) for x, y in shape], fill=255)
        result.paste(picture, (0, 0), mask.resize((width, height), Image.LANCZOS))
        ImageDraw.Draw(result).line(line, fill=(249, 174, 88), width=3)
    return result


def typing(folder: Path) -> None:
    times = [int(time) for time in (folder / "times.txt").read_text().split(",")]
    box = (8, 91, 600, 131)
    frames, lengths = [], []
    for index, time in enumerate(times):
        frame = Image.open(folder / f"{index:04}.bmp").convert("RGB").crop(box)
        until = times[index + 1] if index + 1 < len(times) else time + 1800
        if frames and frames[-1].tobytes() == frame.tobytes():
            lengths[-1] += until - time
        else:
            frames.append(frame)
            lengths.append(until - time)
    frames[0].save(
        IMAGES / "typing.webp", save_all=True, append_images=frames[1:], duration=lengths, loop=0, lossless=True, method=6
    )


def main() -> None:
    folder = Path(sys.argv[1])
    shot = {path.stem: window(path) for path in folder.glob("*.png")}

    def save(name: str, picture: Image.Image) -> None:
        picture.save(IMAGES / f"{name}.webp", quality=92, method=6)

    save("hero", hero(shot["side"], shot["json"], shot["drawio"]))
    for name in ("docx", "pdf", "drawio"):
        save(name, framed(halves(shot[name], shot[f"{name}-light"])))
    save("rustyfiles", framed(halves(shot["rusty-dark"], shot["rusty-light"])))
    save("glass", framed(halves(shot["glass-dark"], shot["glass-light"])))
    for name, source in (("markdown", "side"), ("write", "write"), ("json", "json"), ("svg", "svg"), ("setup", "setup")):
        save(name, framed(shot[source]))
    save("themes", framed(bands([shot[f"theme-{name}"] for name in ("lucid-text", "light", "dark", "black")])))
    save("menu", framed(shot["menu"].crop((0, 0, 640, 300))))
    save("tabs", framed(shot["json"].crop((0, 0, 1080, 110))))
    save("update", framed(shot["update"].crop((0, 0, 1080, 230))))
    typing(folder / "t")


if __name__ == "__main__":
    main()
