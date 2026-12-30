"""Makes docs/images from pictures of the window: round corners, a shadow, dark and light in one. Needs Pillow.

Usage: python scripts/readme-pictures.py <folder with the pictures>

The pictures are those of --demo=<name>, as <name>.png, and <name>-light.png after a click on the moon. theme-<name>.png is --demo=side with --theme=<name>. The folder paper has printed pages, word.png
and so on. The folder t has the frames of the typing effect, 0000.bmp and so on, and times.txt with the milliseconds of each.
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


def lit(size: tuple[int, int], glows: list[tuple[float, float, float, tuple[int, int, int]]]) -> Image.Image:
    """A night sky with soft lights: x, y and radius as parts of the size, and a colour."""
    width, height = size
    # Drawn small: nobody sees it in something so soft, and it is quick.
    small = Image.new("RGB", (width // 8, height // 8), (17, 20, 27))
    for x, y, radius, colour in glows:
        light = Image.new("L", small.size)
        x, y, radius = x * small.width, y * small.height, radius * small.width
        ImageDraw.Draw(light).ellipse((x - radius, y - radius, x + radius, y + radius), fill=150)
        light = light.filter(ImageFilter.GaussianBlur(radius * 0.55))
        small.paste(Image.new("RGB", small.size, colour), (0, 0), light)
    result = small.resize(size, Image.BICUBIC).convert("RGBA")
    # Without some grain, so few dark colours show as steps.
    grain = Image.effect_noise(size, 9).point(lambda value: 255 if value > 128 else 0)
    result.alpha_composite(Image.merge("RGBA", [grain, grain, grain, Image.new("L", size, 5)]))
    return result


def rounded(picture: Image.Image, radius: int) -> Image.Image:
    mask = Image.new("L", (picture.width * 4, picture.height * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, mask.width - 1, mask.height - 1), radius * 4, fill=255)
    result = picture.convert("RGBA")
    result.putalpha(mask.resize(picture.size, Image.LANCZOS))
    return result


ORANGE, BLUE, VIOLET, GREEN = (240, 120, 40), (40, 110, 190), (120, 70, 190), (40, 140, 110)


def staged(picture: Image.Image, first: tuple[int, int, int], second: tuple[int, int, int], room: int = 72) -> Image.Image:
    """The window on a stage with two lights."""
    size = (picture.width + 2 * room, picture.height + 2 * room)
    result = lit(size, [(0.08, 0.05, 0.3, first), (0.95, 0.95, 0.34, second)])
    result.alpha_composite(framed(picture), (room - ROOM, room - ROOM))
    return rounded(result, 24)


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
    size = (1760, 1060)
    result = lit(size, [(0.12, 0.1, 0.26, ORANGE), (0.9, 0.2, 0.26, VIOLET), (0.6, 1.0, 0.3, BLUE)])
    for picture, scale, at in ((left, 0.82, (40, 50)), (right, 0.82, (-40, 50)), (front, 1.08, None)):
        picture = framed(picture)
        picture = picture.resize((round(picture.width * scale), round(picture.height * scale)), Image.LANCZOS)
        x, y = at or ((size[0] - picture.width) // 2, size[1] - picture.height - 24)
        result.alpha_composite(picture, (x if x >= 0 else size[0] - picture.width + x, y))
    return rounded(result, 28)


def show(pictures: list[Image.Image]) -> None:
    """One window that becomes the next kind of file, again and again."""
    pictures = [picture.convert("RGB").resize((900, round(picture.height * 900 / picture.width)), Image.LANCZOS) for picture in pictures]
    frames, lengths = [], []
    for picture, following in zip(pictures, pictures[1:] + pictures[:1]):
        frames.append(picture)
        lengths.append(2000)
        for step in range(1, 7):
            frames.append(Image.blend(picture, following, step / 7))
            lengths.append(45)
    frames[0].save(
        IMAGES / "show.webp", save_all=True, append_images=frames[1:], duration=lengths, loop=0, quality=80, method=6
    )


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


def papers(pages: list[Image.Image]) -> Image.Image:
    """Printed sheets beside each other, as on a desk."""
    size = (1700, 860)
    result = lit(size, [(0.08, 0.1, 0.3, ORANGE), (0.92, 0.9, 0.34, BLUE)])
    angles = (5, 2, -2, -5)
    for index, (page, angle) in enumerate(zip(pages, angles)):
        page = page.convert("RGB")
        page.thumbnail((520, 640), Image.LANCZOS)
        sheet = framed(page).rotate(angle, Image.BICUBIC, expand=True)
        middle = 270 + index * 387
        result.alpha_composite(sheet, (max(0, min(middle - sheet.width // 2, size[0] - sheet.width)), (size[1] - sheet.height) // 2))
    return rounded(result, 24)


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
    show([shot[name] for name in ("side", "docx", "pdf-light", "drawio", "json", "svg")])
    lights = {
        "docx": (BLUE, VIOLET),
        "pdf": (ORANGE, VIOLET),
        "drawio": (GREEN, BLUE),
        "rusty": (VIOLET, BLUE),
        "glass": (ORANGE, BLUE),
    }
    for name in ("docx", "pdf", "drawio"):
        save(name, staged(halves(shot[name], shot[f"{name}-light"]), *lights[name]))
    save("rustyfiles", staged(halves(shot["rusty-dark"], shot["rusty-light"]), *lights["rusty"]))
    save("glass", staged(halves(shot["glass-dark"], shot["glass-light"]), *lights["glass"]))
    for name, source, first, second in (
        ("markdown", "side", ORANGE, BLUE),
        ("write", "write", VIOLET, ORANGE),
        ("json", "json", GREEN, ORANGE),
        ("svg", "svg", BLUE, GREEN),
        ("setup", "setup", ORANGE, BLUE),
        ("settings", "files", VIOLET, BLUE),
        ("search", "search", GREEN, ORANGE),
    ):
        save(name, staged(shot[source], first, second))
    save("themes", staged(bands([shot[f"theme-{name}"] for name in ("lucid-text", "light", "dark", "black")]), ORANGE, VIOLET))
    save("menu", staged(shot["menu"].crop((0, 0, 640, 300)), BLUE, ORANGE, 40))
    save("tabs", staged(shot["json"].crop((0, 0, 1080, 110)), ORANGE, BLUE, 40))
    save("update", staged(shot["update"].crop((0, 0, 1080, 230)), GREEN, ORANGE, 40))
    save("print", papers([Image.open(folder / f"paper/{name}.png") for name in ("word", "code", "markdown", "drawio")]))
    typing(folder / "t")


if __name__ == "__main__":
    main()
