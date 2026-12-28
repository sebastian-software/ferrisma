"""Optional Chromium rendering check for webp_icc.py. Use trusted local files."""

import argparse
import base64
import json
from pathlib import Path

from playwright.sync_api import sync_playwright

from webp_icc import BASE, FIXTURES, PINS, fixture, profile, replace_profile


CANVAS_CHECK = """
async ([first, second, colorSpace]) => {
  async function pixels(encoded) {
    const image = new Image();
    image.src = "data:image/webp;base64," + encoded;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;
    const context = canvas.getContext("2d", { colorSpace, willReadFrequently: true });
    if (context.getContextAttributes().colorSpace !== colorSpace)
      throw new Error("Unsupported canvas color space");
    context.drawImage(image, 0, 0);
    const frame = context.getImageData(0, 0, canvas.width, canvas.height, { colorSpace });
    if (frame.colorSpace !== colorSpace) throw new Error("Unexpected readback color space");
    return frame.data;
  }
  const a = await pixels(first), b = await pixels(second);
  if (a.length !== b.length) throw new Error("Inconsistent decoded lengths");
  let changed = 0, peak = 0;
  for (let i = 0; i < a.length; i += 4) {
    if (a[i+3] !== b[i+3]) throw new Error("Canvas alpha changed");
    const delta = Math.max(Math.abs(a[i]-b[i]), Math.abs(a[i+1]-b[i+1]),
                           Math.abs(a[i+2]-b[i+2]));
    if (delta) changed++;
    peak = Math.max(peak, delta);
  }
  return { pixels: a.length / 4, changed, max_channel_delta: peak };
}
"""


def compare(page, data):
    original = base64.b64encode(data).decode("ascii")
    results = {}
    for name in PINS:
        if name != BASE:
            other = replace_profile(data, profile(name))
            candidate = base64.b64encode(other).decode("ascii")
            results[name] = {
                space: page.evaluate(CANVAS_CHECK, [original, candidate, space])
                for space in ("srgb", "display-p3")
            }
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium", help="Path to a local Chromium executable")
    parser.add_argument("webp", type=Path, nargs="*")
    args = parser.parse_args()
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium)
        page = browser.new_page(offline=True)
        print(json.dumps({"chromium": browser.version}))
        grid = fixture()
        p3 = (FIXTURES / "DisplayP3-v4.icc").read_bytes()
        control = page.evaluate(CANVAS_CHECK, [
            base64.b64encode(grid).decode("ascii"),
            base64.b64encode(replace_profile(grid, p3)).decode("ascii"),
            "srgb",
        ])
        if control["max_channel_delta"] <= 1:
            raise ValueError("Canvas ignored the deliberately different Display P3 profile")
        print(json.dumps({"case": "control-display-p3", **control}))
        print(json.dumps({"case": "grid-alpha", "results": compare(page, grid)}))
        for path in args.webp:
            print(json.dumps({"case": path.name, "results": compare(page, path.read_bytes())}))
        browser.close()


if __name__ == "__main__":
    main()
