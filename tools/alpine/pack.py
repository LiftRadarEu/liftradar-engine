"""A resort's land for the alpine 3D map (docs/alpine-plan.md), as files the viewer loads whole:

  python tools/alpine/pack.py at/hintertux --out web/public/alpine

heights-5/-10/-20.gz   the resort's square, metres between points (a viewer takes one: its quality's)
cover-10/-20.gz        near: forest, bare ground, ice, water, 0-255 each (ESA WorldCover)
meta.json              the frame, every file's size and points a side, and the credits

With --horizon, the mountains round it too, FAR_KM across, and a wider square: far-60/-120.gz, farcover-60/-120.gz.

Heights: 0.1 m steps over `min`, u16, each less its neighbours' prediction (left + up - up-left),
the low bytes then the high ones, gzipped. Cover: the four planes one after another, gzipped.
The square is laid out as the core's plan_resort does: linear in Mercator, centred on the outline's box.

Needs numpy, pillow, rasterio, scipy. Terrain from Mapterhorn, cover from ESA WorldCover 2021.
"""
import argparse, concurrent.futures, gzip, io, json, math, pathlib, urllib.request
import numpy as np
import rasterio
from PIL import Image
from rasterio.warp import Resampling, reproject
from rasterio.transform import from_origin
from scipy.ndimage import gaussian_filter, map_coordinates

EARTH = 40075016.686
MARGIN_M = 800  # land round the outline, at least: look.json's resort.marginM
HORIZON_MARGIN_M = 2500  # ...with --horizon
FAR_KM = 64
WIDE_M = 9000  # half a side; wider than this, no 5 m heights
OUTLINES = "https://tiles.liftradar.eu/ski/v1/resorts.geojson"
DEM = "https://tiles.mapterhorn.com/{z}/{x}/{y}.webp"
COVER = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{t}_Map.tif"
CREDITS = [
    {"text": "Mapterhorn", "url": "https://mapterhorn.com/attribution"},
    {"text": "© ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium",
     "url": "https://esa-worldcover.org"},
]


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (alpine pack builder)"})
    return urllib.request.urlopen(request, timeout=60).read()


def points(c):
    if isinstance(c[0], (int, float)):
        yield c
    else:
        for x in c:
            yield from points(x)


def merc(lon, lat):
    return (lon + 180) / 360, (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2


def frame(resort):
    """The middle of the outline's box (Mercator 0-1), ground metres a Mercator unit, half its side in metres."""
    for f in json.loads(get(OUTLINES))["features"]:
        if f["properties"]["id"] == resort:
            ps = list(points(f["geometry"]["coordinates"]))
            break
    else:
        raise SystemExit(f"no outline for {resort}")
    w, e = min(p[0] for p in ps), max(p[0] for p in ps)
    s, n = min(p[1] for p in ps), max(p[1] for p in ps)
    scale = math.cos(math.radians((s + n) / 2)) * EARTH
    (x0, y0), (x1, y1) = merc(w, n), merc(e, s)
    return ((x0 + x1) / 2, (y0 + y1) / 2), scale, max(x1 - x0, y1 - y0) / 2 * scale


def dem_tile(z, x, y):
    """A tile's heights, 512 square; where the source has none this fine, its parent's, enlarged."""
    try:
        a = np.asarray(Image.open(io.BytesIO(get(DEM.format(z=z, x=x, y=y)))).convert("RGB")).astype(np.float64)
        return a[..., 0] * 256 + a[..., 1] + a[..., 2] / 256 - 32768
    except urllib.error.HTTPError as err:
        if err.code != 404 or z <= 8:
            raise
        up = dem_tile(z - 1, x // 2, y // 2)
        part = up[(y % 2) * 256:(y % 2) * 256 + 256, (x % 2) * 256:(x % 2) * 256 + 256]
        return part.repeat(2, 0).repeat(2, 1)


def heights(centre, scale, half, n, z):
    size = 512 * 2**z
    axis = np.linspace(-half, half, n) / scale
    px, py = (centre[0] + axis) * size - 0.5, (centre[1] + axis) * size - 0.5
    x0, x1, y0, y1 = int(px[0] // 512), int((px[-1] + 2) // 512), int(py[0] // 512), int((py[-1] + 2) // 512)
    ids = [(z, x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        tiles = list(pool.map(lambda t: dem_tile(*t), ids))
    across = x1 - x0 + 1
    land = np.vstack([np.hstack(tiles[r * across:(r + 1) * across]) for r in range(y1 - y0 + 1)])
    # Averaged down to the grid's step first, so ridges don't alias.
    step_px = (2 * half / (n - 1)) / (scale / size)
    if step_px > 1.5:
        land = gaussian_filter(land, step_px * 0.35)
    yy, xx = np.meshgrid(py - y0 * 512, px - x0 * 512, indexing="ij")
    print(f"  {len(ids)} tiles at zoom {z}, {scale / size:.1f} m a pixel, for {n} x {n}")
    return map_coordinates(land, [yy, xx], order=1)


def cover(centre, scale, half, n):
    """Forest, bare ground, ice and water over the square, the share of each cell, 0-1."""
    side = 2 * half / scale * EARTH
    step = side / (n - 1)
    left, top = (centre[0] - 0.5) * EARTH - side / 2, (0.5 - centre[1]) * EARTH + side / 2
    to = from_origin(left - step / 2, top + step / 2, step, step)
    lon = lambda m: m / EARTH * 360
    lat = lambda m: math.degrees(math.atan(math.sinh(m / EARTH * 2 * math.pi)))
    names = {
        f"{'N' if b >= 0 else 'S'}{abs(b):02d}{'E' if a >= 0 else 'W'}{abs(a):03d}"
        for b in range(int(lat(top - side) // 3) * 3, int(lat(top) // 3) * 3 + 1, 3)
        for a in range(int(lon(left) // 3) * 3, int(lon(left + side) // 3) * 3 + 1, 3)
    }
    out = np.zeros((4, n, n), np.float32)
    for name in names:
        with rasterio.open("/vsicurl/" + COVER.format(t=name)) as src:
            window = rasterio.windows.from_bounds(
                max(lon(left) - 0.02, src.bounds.left), max(lat(top - side) - 0.02, src.bounds.bottom),
                min(lon(left + side) + 0.02, src.bounds.right), min(lat(top) + 0.02, src.bounds.top), src.transform)
            shrink = max(1, int(step / scale * EARTH * scale / EARTH / 25))
            shape = (int(window.height / shrink), int(window.width / shrink))
            classes = src.read(1, window=window, out_shape=shape)
            at = src.window_transform(window) * rasterio.Affine.scale(window.width / shape[1], window.height / shape[0])
            for k, wanted in enumerate([(10, 95), (60,), (70,), (80,)]):
                part = np.zeros((n, n), np.float32)
                reproject(np.isin(classes, wanted).astype(np.float32), part, src_transform=at, src_crs=src.crs,
                          dst_transform=to, dst_crs="EPSG:3857", resampling=Resampling.average if step > 25 else Resampling.bilinear)
                out[k] = np.maximum(out[k], part)
    return out


def write_heights(path, h):
    low = float(np.floor(h.min()))
    q = np.round((h - low) * 10).astype(np.int64)
    p = np.zeros_like(q)
    p[1:, 1:] = q[1:, :-1] + q[:-1, 1:] - q[:-1, :-1]
    p[0, 1:], p[1:, 0] = q[0, :-1], q[:-1, 0]
    d = ((q - p) & 0xFFFF).astype(np.uint16).ravel()
    data = gzip.compress((d & 255).astype(np.uint8).tobytes() + (d >> 8).astype(np.uint8).tobytes(), 9, mtime=0)
    path.write_bytes(data)
    return {"file": path.name, "n": h.shape[0], "min": low, "bytes": len(data)}


def write_cover(path, c):
    data = gzip.compress(np.round(np.clip(c, 0, 1) * 255).astype(np.uint8).tobytes(), 9, mtime=0)
    path.write_bytes(data)
    return {"file": path.name, "n": c.shape[1], "bytes": len(data)}


def add_horizon(out, meta, centre, scale):
    far = heights(centre, scale, FAR_KM * 500, 1025, 11)
    meta["far"] = {"60": write_heights(out / "far-60.gz", far), "120": write_heights(out / "far-120.gz", far[::2, ::2])}
    wide = cover(centre, scale, FAR_KM * 500, 1025)
    meta["farCover"] = {"60": write_cover(out / "farcover-60.gz", wide), "120": write_cover(out / "farcover-120.gz", wide[:, ::2, ::2])}
    return wide


def main():
    args = argparse.ArgumentParser()
    args.add_argument("resort")
    args.add_argument("--out", required=True)
    args.add_argument("--horizon", action="store_true")
    args = args.parse_args()
    out = pathlib.Path(args.out) / args.resort
    out.mkdir(parents=True, exist_ok=True)
    centre, scale, box = frame(args.resort)
    # A whole number of 40 m, so every step (5, 10, 20) lands on the same corners.
    half = math.ceil((box + (HORIZON_MARGIN_M if args.horizon else MARGIN_M)) / 40) * 40
    print(f"{args.resort}: {2 * half / 1000:.1f} km a side")
    fine = heights(centre, scale, half, 2 * half // 5 + 1, 14)
    meta = {"v": 1, "resort": args.resort, "halfM": half, "marginM": half - box, "credits": CREDITS}
    smooth = {5: fine, 10: gaussian_filter(fine, 0.7)[::2, ::2], 20: gaussian_filter(fine, 1.4)[::4, ::4]}
    # A wide resort at 5 m would be over 10 MB: its light is as fine as its grid.
    if half > WIDE_M:
        del smooth[5]
    meta["heights"] = {str(s): write_heights(out / f"heights-{s}.gz", h) for s, h in smooth.items()}
    near = cover(centre, scale, half, 2 * half // 10 + 1)
    meta["cover"] = {"10": write_cover(out / "cover-10.gz", near), "20": write_cover(out / "cover-20.gz", near[:, ::2, ::2])}
    wide = None
    if args.horizon:
        meta["farHalfM"] = FAR_KM * 500
        wide = add_horizon(out, meta, centre, scale)
    (out / "meta.json").write_text(json.dumps(meta, indent=1, ensure_ascii=False))
    for k, name in enumerate(["forest", "bare", "ice", "water"]):
        print(f"  {name}: {near[k].mean():.0%} near" + (f", {wide[k].mean():.0%} far" if args.horizon else ""))
    for group in ("heights", "cover", "far", "farCover"):
        print(f"  {group}:", {k: f"{v['bytes'] / 1e6:.2f} MB" for k, v in meta.get(group, {}).items()})


main()
