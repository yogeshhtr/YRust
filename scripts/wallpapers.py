"""Makes the wallpaper gallery of rust-settings (plugins/rust-settings/data/wallpapers.txt and .bin) again.

To add a picture, add a line to wallpapers.txt and run this: topic, title, author, licence and source, tabs between them.
Source is owner/repository/commit/path on GitHub: a full commit id, the path percent-encoded, a JPEG or a PNG.
Only pictures whose licence lets anyone share them; put the project into data/WALLPAPERS.md.
The last two columns (size of the file, size of its preview) and the previews are written by this script. Needs Pillow.
"""
import io, pathlib, time, urllib.request
from PIL import Image

Image.MAX_IMAGE_PIXELS = None
DATA = pathlib.Path(__file__).resolve().parent.parent / "plugins/rust-settings/data"
SIZE = (384, 216)


def preview(im):
    im = im.convert("RGB")
    w, h = im.size
    cw, ch = min(w, h * 16 // 9), min(h, w * 9 // 16)  # the middle, 16:9
    im = im.crop(((w - cw) // 2, (h - ch) // 2, (w + cw) // 2, (h + ch) // 2)).resize(SIZE, Image.LANCZOS)
    out = io.BytesIO()
    im.save(out, "JPEG", quality=72, optimize=True, progressive=True)
    return out.getvalue()


def main():
    lines, pictures = [], b""
    for line in (DATA / "wallpapers.txt").read_text("utf-8").splitlines():
        fields = line.split("\t")[:5]
        request = urllib.request.Request("https://raw.githubusercontent.com/" + fields[4], headers={"User-Agent": "wallpaper-previews"})
        data = urllib.request.urlopen(request, timeout=120).read()
        small = preview(Image.open(io.BytesIO(data)))
        pictures += small
        lines.append("\t".join(fields + [str(len(data)), str(len(small))]))
        print(fields[1], len(data), len(small))
        time.sleep(1)
    (DATA / "wallpapers.txt").write_text("\n".join(lines) + "\n", "utf-8", newline="\n")
    (DATA / "wallpapers.bin").write_bytes(pictures)


if __name__ == "__main__":
    main()
