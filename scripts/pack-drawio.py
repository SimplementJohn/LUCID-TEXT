"""Packs the shapes and pictures of draw.io for the diagram view: python scripts/pack-drawio.py <checkout of jgraph/drawio>

Only data is taken, nothing of draw.io is run. A pack: "LTP1", the number of entries, then for each one its name, where
it begins, how long it is and whether it is deflated, then the bytes.
"""

import base64
import re
import shutil
import struct
import sys
import zlib
from pathlib import Path

OUT = Path(__file__).parent.parent / "crates/ui/preview/assets/drawio"


def pack(entries: dict[str, tuple[bytes, bool]]) -> bytes:
    head, body = [b"LTP1", struct.pack("<I", len(entries))], []
    offset = 0
    for name, (data, deflated) in sorted(entries.items()):
        raw = name.encode()
        head.append(struct.pack("<H", len(raw)) + raw + struct.pack("<IIB", offset, len(data), deflated))
        body.append(data)
        offset += len(data)
    return b"".join(head + body)


def deflate(data: bytes) -> bytes:
    packer = zlib.compressobj(9, zlib.DEFLATED, -15)
    return packer.compress(data) + packer.flush()


def main() -> None:
    web = Path(sys.argv[1]) / "src/main/webapp"
    source = (web / "js/stencils.min.js").read_text("utf-8")
    stencils = {}
    for file, data in re.findall(r"f\['([^']+)'\]\s*=\s*'([^']*)'", source):
        stencils[file.removesuffix(".xml")] = (base64.b64decode(data), True)
    pictures = {}
    for path in [*(web / "img").rglob("*"), *(web / "stencils").rglob("*")]:
        name = path.relative_to(web).as_posix().removeprefix("img/")
        if path.suffix == ".svg":
            pictures[name] = (deflate(path.read_bytes()), True)
        elif path.suffix == ".png":
            pictures[name] = (path.read_bytes(), False)
    if len(stencils) < 200 or len(pictures) < 2000:
        sys.exit(f"draw.io keeps its shapes in another way now: {len(stencils)} and {len(pictures)}")
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "stencils.pack").write_bytes(pack(stencils))
    (OUT / "pictures.pack").write_bytes(pack(pictures))
    shutil.copy(web / "stencils/LICENSE", OUT / "LICENSE-ICONS")
    shutil.copy(Path(sys.argv[1]) / "LICENSE", OUT / "LICENSE")
    print(len(stencils), "libraries,", len(pictures), "pictures")


if __name__ == "__main__":
    main()
