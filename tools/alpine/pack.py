"""A resort's land for the alpine 3D map (docs/alpine-plan.md), as files the viewer loads whole:

  python tools/alpine/pack.py at/hintertux --out web/public/alpine
  python tools/alpine/pack.py --all --out <dir>    every resort with an outline that has no pack there yet, or
                                                   whose outline has moved since, a few at once

heights-5/-10/-20.gz   the resort's square, metres between points (a viewer takes one: its quality's)
cover-10/-20.gz        near: forest, bare ground, ice, water, 0-255 each (ESA WorldCover)
meta.json              the frame, every file's name, size and points a side, and the credits

An elongated resort's has cutheights-5/-10/-20.gz and cutcover-10/-20.gz too: the same squares, but only the rectangle the
viewer draws of them (meta.json's cutM), the rest as it is at its edge, which packs to nothing. Engines before them take the
whole squares.

A file's name ends in a hash of what's in it (heights-10.1a2b3c4d.gz), so it can be cached for good: only meta.json changes.

With --horizon, the mountains round it too, FAR_KM across, and a wider square: far-60/-120.gz, farcover-60/-120.gz.

Heights: 0.1 m steps over `min`, u16, each less its neighbours' prediction (left + up - up-left),
the low bytes then the high ones, gzipped. Cover: the four planes one after another, gzipped.
The square is laid out as the core's plan_resort does: linear in Mercator, centred on the outline's box.

Needs numpy, pillow, pmtiles, rasterio, scipy. Terrain from Mapterhorn, cover from ESA WorldCover 2021. Mapterhorn asks
for bulk reads from its PMTiles archives, not its tile server: only the parts wanted are read, close ones in one request.
"""
import argparse, concurrent.futures, contextlib, functools, gzip, hashlib, io, json, math, pathlib, shutil, time
import urllib.error, urllib.request
import numpy as np
import rasterio
from PIL import Image
from pmtiles.tile import Compression, deserialize_directory, deserialize_header, find_tile, zxy_to_tileid
from rasterio.warp import Resampling, reproject
from rasterio.transform import from_origin
from scipy.interpolate import griddata
from scipy.ndimage import gaussian_filter, map_coordinates

EARTH = 40075016.686
MARGIN_M = 800  # land round the outline, at least: look.json's resort.marginM
HORIZON_MARGIN_M = 2500  # ...with --horizon
FAR_KM = 64
MOVED_M = 300  # a side of the outline's box further than this from the pack's: made again
BESIDE_M = 2500  # land beside an elongated resort's outline, at least; this and NARROW as the core's alpine/pack.rs
NARROW = 0.75  # a rectangle this much narrower than the square, or more, is cut
WIDE_M = 9000  # half a side; wider than this, no 5 m heights
OUTLINES = "https://tiles.liftradar.eu/ski/v1/resorts.geojson"
DEM = "https://download.mapterhorn.com/{name}.pmtiles"
DEM_PLANET_ZOOM = 12  # the planet's archive goes this deep; finer tiles are in one archive for each tile at zoom 6
GAP = 256 * 1024  # tiles this close in an archive are read in one request
MOST = 8 * 1024 * 1024  # ...of this size at most
COVER = "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/ESA_WorldCover_10m_2021_v200_{t}_Map.tif"
# Faults in the surveys themselves, too deep or tall for their width to be land: from and to (lon, lat), metres round that line.
# Found by comparing every pack with Copernicus GLO-30 and Terrain Tiles; mended from the land round them.
FAULTS = [
    ((12.08921, 46.68695), (12.08921, 46.68695), 60),  # a hole, 490 m: Dolomites
    ((5.94298, 60.41535), (5.94298, 60.41535), 60),  # a hole, 310 m: Eikedalen
    ((6.55839, 45.23674), (6.55839, 45.23674), 90),  # a hole, 510 m: Val Thorens
    ((6.56356, 45.24214), (6.56356, 45.24214), 60),  # a hole, 130 m: Val Thorens
    ((6.57007, 45.24614), (6.57007, 45.24614), 60),  # a hole, 100 m: Val Thorens
    ((6.46986, 45.31712), (6.46986, 45.31712), 80),  # a ring, 90 m: Les Menuires
    ((11.52644, 46.32755), (11.53346, 46.32742), 45),  # a trench, 170 m: Val di Fiemme
    ((11.25162, 45.94707), (11.25744, 45.94648), 75),  # a wedge, 100 m: Lavarone
    ((6.13427, 44.97133), (6.13427, 44.97133), 130),  # a block, 490 m: Les 2 Alpes
]
GROUPS = ("heights", "cover", "cutHeights", "cutCover", "far", "farCover")
CREDITS = [
    {"text": "Mapterhorn", "url": "https://mapterhorn.com/attribution"},
    {"text": "© ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover consortium",
     "url": "https://esa-worldcover.org"},
]


def get(url, start=None, length=None):
    headers = {"User-Agent": "Mozilla/5.0 (alpine pack builder)"}
    if start is not None:
        headers["Range"] = f"bytes={start}-{start + length - 1}"
    for wait in (2, 10, 30, None):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60) as response:
                if start is not None and response.status != 206:
                    raise RuntimeError(f"{url} doesn't answer with a part of the file")
                return response.read()
        except OSError as err:
            # Missing is missing; anything else (a dropped connection, a busy server) is worth another try.
            if wait is None or getattr(err, "code", None) in (403, 404):
                raise
            time.sleep(wait)


def points(c):
    if isinstance(c[0], (int, float)):
        yield c
    else:
        for x in c:
            yield from points(x)


def merc(lon, lat):
    return (lon + 180) / 360, (1 - math.asinh(math.tan(math.radians(lat))) / math.pi) / 2


@functools.cache
def outlines():
    return {f["properties"]["id"]: f["geometry"] for f in json.loads(get(OUTLINES))["features"]}


def frame(resort):
    """The outline's box (west, south, east, north), its middle (Mercator 0-1), ground metres a Mercator unit, half its side in metres."""
    if resort not in outlines():
        raise RuntimeError(f"no outline for {resort}")
    ps = list(points(outlines()[resort]["coordinates"]))
    w, e = min(p[0] for p in ps), max(p[0] for p in ps)
    s, n = min(p[1] for p in ps), max(p[1] for p in ps)
    scale = math.cos(math.radians((s + n) / 2)) * EARTH
    (x0, y0), (x1, y1) = merc(w, n), merc(e, s)
    return (w, s, e, n), ((x0 + x1) / 2, (y0 + y1) / 2), scale, max(x1 - x0, y1 - y0) / 2 * scale


def cut_round(around, scale, half):
    """How much of the square the viewer draws: half of it each way, metres, east and south. The core's alpine/pack.rs has the same."""
    w, s, e, n = around
    (x0, y0), (x1, y1) = merc(w, n), merc(e, s)
    cuts = (math.ceil((side / 2 * scale + BESIDE_M) / 40) * 40 for side in (x1 - x0, y1 - y0))
    return [cut if cut <= half * NARROW else half for cut in cuts]


class Archive:
    """A PMTiles archive, read by parts: where each of its tiles is."""

    def __init__(self, name):
        self.url = DEM.format(name=name)
        try:
            start = get(self.url, 0, 16384)
        except urllib.error.HTTPError as err:
            if err.code != 404:
                raise
            self.root = []  # no land this fine there
            return
        self.leaves = {}
        self.header = deserialize_header(start[:127])
        if self.header["internal_compression"] != Compression.GZIP:
            raise RuntimeError(f"{self.url}: its directories aren't gzipped")
        at, length = self.header["root_offset"], self.header["root_length"]
        self.root = deserialize_directory(start[at:at + length])

    def leaf(self, offset, length):
        if offset not in self.leaves:
            self.leaves[offset] = deserialize_directory(get(self.url, self.header["leaf_directory_offset"] + offset, length))
        return self.leaves[offset]

    def find(self, z, x, y):
        """A tile's place in the file (offset, length), or None."""
        directory, tile = self.root, zxy_to_tileid(z, x, y)
        while entry := find_tile(directory, tile) if directory else None:
            if entry.run_length:
                return self.header["tile_data_offset"] + entry.offset, entry.length
            directory = self.leaf(entry.offset, entry.length)
        return None


@functools.cache
def archive(name):
    return Archive(name)


def dem_place(z, x, y):
    """Where the tile's heights are: its archive and place there, and its zoom; its parent's where there's none this fine."""
    while True:
        k = z - 6
        source = archive("planet" if z <= DEM_PLANET_ZOOM else f"6-{x >> k}-{y >> k}")
        if place := source.find(z, x, y):
            return source.url, place, z
        if z <= 8:
            raise RuntimeError(f"no heights at {z}/{x}/{y}")
        z, x, y = z - 1, x // 2, y // 2


def read_places(places):
    """The bytes at each (address, (offset, length)), those close to each other read together."""
    runs = []
    for url, (offset, length) in sorted(places):
        last = runs[-1] if runs else None
        if last and last[0] == url and offset - last[2] <= GAP and offset + length - last[1] <= MOST:
            last[2] = max(last[2], offset + length)
        else:
            runs.append([url, offset, offset + length])
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        read = list(pool.map(lambda r: get(r[0], r[1], r[2] - r[1]), runs))
    out = {}
    for url, (offset, length) in places:
        for (of, start, end), data in zip(runs, read):
            if of == url and start <= offset and offset + length <= end:
                out[url, (offset, length)] = data[offset - start:offset - start + length]
                break
    print(f"  {len(places)} tiles read in {len(runs)} requests, {sum(map(len, read)) / 1e6:.0f} MB")
    return out


def dem_tiles(ids):
    """The tiles' heights, 512 square each; where the source has none this fine, its parent's part, enlarged."""
    found = [dem_place(*i) for i in ids]
    data = read_places({(url, place) for url, place, _ in found})

    @functools.lru_cache(maxsize=16)
    def decoded(url, place):
        a = np.asarray(Image.open(io.BytesIO(data[url, place])).convert("RGB")).astype(np.float64)
        return a[..., 0] * 256 + a[..., 1] + a[..., 2] / 256 - 32768

    out = []
    for (z, x, y), (url, place, at) in zip(ids, found):
        times = 2 ** (z - at)
        part = 512 // times
        row, column = (y % times) * part, (x % times) * part
        out.append(decoded(url, place)[row:row + part, column:column + part].repeat(times, 0).repeat(times, 1))
    return out


def heights(centre, scale, half, n, z):
    size = 512 * 2**z
    axis = np.linspace(-half, half, n) / scale
    px, py = (centre[0] + axis) * size - 0.5, (centre[1] + axis) * size - 0.5
    x0, x1, y0, y1 = int(px[0] // 512), int((px[-1] + 2) // 512), int(py[0] // 512), int((py[-1] + 2) // 512)
    ids = [(z, x, y) for y in range(y0, y1 + 1) for x in range(x0, x1 + 1)]
    tiles = dem_tiles(ids)
    across = x1 - x0 + 1
    land = np.vstack([np.hstack(tiles[r * across:(r + 1) * across]) for r in range(y1 - y0 + 1)])
    # Averaged down to the grid's step first, so ridges don't alias.
    step_px = (2 * half / (n - 1)) / (scale / size)
    if step_px > 1.5:
        land = gaussian_filter(land, step_px * 0.35)
    yy, xx = np.meshgrid(py - y0 * 512, px - x0 * 512, indexing="ij")
    print(f"  {len(ids)} tiles at zoom {z}, {scale / size:.1f} m a pixel, for {n} x {n}")
    return map_coordinates(land, [yy, xx], order=1)


def grid_of(land):
    """The metres between a coarse survey's own points, where they show in land at 5 m as ribs in low light; None where not.

    Between its points such a survey is drawn straight, so the slope breaks at each: a period stands out in the slope's change.
    """
    h = gaussian_filter(land, 0.7)[::2, ::2]
    found = (0, 0)
    for lines in (h, h.T):
        bend = np.diff(lines, 2, axis=1)
        bend -= bend.mean(1, keepdims=True)
        power = (np.abs(np.fft.rfft(bend * np.hanning(bend.shape[1]), axis=1)) ** 2).mean(0)
        often = np.fft.rfftfreq(bend.shape[1], 10)
        band = (often > 1 / 60) & (often < 1 / 21)
        found = max(found, (power[band].max() / np.median(power[band]), 1 / often[band][power[band].argmax()]))
    # Past 45 m it's the land itself that's wavier.
    return found[1] if found[0] > 6 and found[1] < 45 else None


def ribless(land):
    """land at 5 m, a coarse survey's ribs smoothed out: gr/parnassos (30 m) looked like corduroy."""
    metres = grid_of(land)
    if not metres:
        return land
    print(f"  a survey of {metres:.0f} m, smoothed")
    return gaussian_filter(land, 0.45 * metres / 5)


def mend(land, centre, scale, half, faults=FAULTS):
    """The surveys' faults filled in from the land round them."""
    n = len(land)
    step = 2 * half / (n - 1)
    for start, end, radius in faults:
        (ax, ay), (bx, by) = (((m[0] - centre[0]) * scale, (m[1] - centre[1]) * scale) for m in (merc(*start), merc(*end)))
        rim = radius + 4 * step
        x0, x1, y0, y1 = (math.floor((v + half) / step) for v in (min(ax, bx) - rim, max(ax, bx) + rim, min(ay, by) - rim, max(ay, by) + rim))
        x0, x1, y0, y1 = max(x0, 0), min(x1 + 2, n), max(y0, 0), min(y1 + 2, n)
        if x0 >= x1 or y0 >= y1:
            continue
        yy, xx = np.mgrid[y0:y1, x0:x1] * step - half
        dx, dy = bx - ax, by - ay
        along = np.clip(((xx - ax) * dx + (yy - ay) * dy) / max(dx * dx + dy * dy, 1e-9), 0, 1)
        away = np.hypot(xx - ax - along * dx, yy - ay - along * dy)
        bad, known = away < radius, (away >= radius) & (away < rim)
        if not bad.any() or not known.any():
            continue
        at, z = np.column_stack([yy[known], xx[known]]), land[y0:y1, x0:x1][known]
        filled = griddata(at, z, (yy[bad], xx[bad]), method="linear")
        # Outside the rim's hull, at the square's edge: the nearest of it.
        nearest = griddata(at, z, (yy[bad], xx[bad]), method="nearest")
        land[y0:y1, x0:x1][bad] = np.where(np.isnan(filled), nearest, filled)
        print(f"  a fault mended at {start[1]}, {start[0]}")
    return land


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


def cut_out(a, half, cut, rest=None):
    """The last two axes' square `a` with only `cut` of it, and outside it `rest`, or as it is at its edge."""
    n = a.shape[-1]
    (c0, c1), (r0, r1) = ((out, n - 1 - out) for out in (round((half - c) / (2 * half) * (n - 1)) for c in cut))
    kept = a[..., r0:r1 + 1, c0:c1 + 1]
    around = [(0, 0)] * (a.ndim - 2) + [(r0, n - 1 - r1), (c0, n - 1 - c1)]
    return np.pad(kept, around, mode="edge") if rest is None else np.pad(kept, around, constant_values=rest)


def write_pack(path, data):
    """Writes `data` as `path`, its hash in the name, in place of the file's older versions."""
    path = path.with_name(f"{path.stem}.{hashlib.sha256(data).hexdigest()[:8]}.gz")
    for old in path.parent.glob(f"{path.name.split('.')[0]}.*gz"):
        old.unlink()
    path.write_bytes(data)
    return path.name


def write_heights(path, h):
    low = float(np.floor(h.min()))
    q = np.round((h - low) * 10).astype(np.int64)
    p = np.zeros_like(q)
    p[1:, 1:] = q[1:, :-1] + q[:-1, 1:] - q[:-1, :-1]
    p[0, 1:], p[1:, 0] = q[0, :-1], q[:-1, 0]
    d = ((q - p) & 0xFFFF).astype(np.uint16).ravel()
    data = gzip.compress((d & 255).astype(np.uint8).tobytes() + (d >> 8).astype(np.uint8).tobytes(), 9, mtime=0)
    return {"file": write_pack(path, data), "n": h.shape[0], "min": low, "bytes": len(data)}


def write_cover(path, c):
    data = gzip.compress(np.round(np.clip(c, 0, 1) * 255).astype(np.uint8).tobytes(), 9, mtime=0)
    return {"file": write_pack(path, data), "n": c.shape[1], "bytes": len(data)}


def add_horizon(out, meta, centre, scale):
    far = heights(centre, scale, FAR_KM * 500, 1025, 11)
    meta["far"] = {"60": write_heights(out / "far-60.gz", far), "120": write_heights(out / "far-120.gz", far[::2, ::2])}
    wide = cover(centre, scale, FAR_KM * 500, 1025)
    meta["farCover"] = {"60": write_cover(out / "farcover-60.gz", wide), "120": write_cover(out / "farcover-120.gz", wide[:, ::2, ::2])}
    return wide


def build(resort, folder, horizon=False):
    out = pathlib.Path(folder) / resort
    out.mkdir(parents=True, exist_ok=True)
    around, centre, scale, box = frame(resort)
    # A whole number of 40 m, so every step (5, 10, 20) lands on the same corners.
    half = math.ceil((box + (HORIZON_MARGIN_M if horizon else MARGIN_M)) / 40) * 40
    print(f"{resort}: {2 * half / 1000:.1f} km a side")
    fine = ribless(mend(heights(centre, scale, half, 2 * half // 5 + 1, 14), centre, scale, half))
    meta = {"v": 1, "resort": resort, "halfM": half, "marginM": half - box, "box": around, "credits": CREDITS}
    smooth = {5: fine, 10: gaussian_filter(fine, 0.7)[::2, ::2], 20: gaussian_filter(fine, 1.4)[::4, ::4]}
    # A wide resort at 5 m would be over 10 MB: its light is as fine as its grid.
    if half > WIDE_M:
        del smooth[5]
    meta["heights"] = {str(s): write_heights(out / f"heights-{s}.gz", h) for s, h in smooth.items()}
    near = cover(centre, scale, half, 2 * half // 10 + 1)
    meta["cover"] = {"10": write_cover(out / "cover-10.gz", near), "20": write_cover(out / "cover-20.gz", near[:, ::2, ::2])}
    cut = cut_round(around, scale, half)
    if not horizon and min(cut) < half:
        print(f"  cut to {2 * cut[0] / 1000:.1f} by {2 * cut[1] / 1000:.1f} km")
        meta["cutM"] = cut
        meta["cutHeights"] = {str(s): write_heights(out / f"cutheights-{s}.gz", cut_out(h, half, cut)) for s, h in smooth.items()}
        cover_cut = cut_out(near, half, cut, 0)
        meta["cutCover"] = {"10": write_cover(out / "cutcover-10.gz", cover_cut),
                            "20": write_cover(out / "cutcover-20.gz", cover_cut[:, ::2, ::2])}
    wide = None
    if horizon:
        meta["farHalfM"] = FAR_KM * 500
        wide = add_horizon(out, meta, centre, scale)
    (out / "meta.json").write_text(json.dumps(meta, indent=1, ensure_ascii=False))
    # An earlier pack's files, under their old hashes.
    named = {x["file"] for group in GROUPS for x in meta.get(group, {}).values()}
    for old in out.glob("*.gz"):
        if old.name not in named:
            old.unlink()
    for k, name in enumerate(["forest", "bare", "ice", "water"]):
        print(f"  {name}: {near[k].mean():.0%} near" + (f", {wide[k].mean():.0%} far" if horizon else ""))
    for group in GROUPS:
        print(f"  {group}:", {k: f"{v['bytes'] / 1e6:.2f} MB" for k, v in meta.get(group, {}).items()})


def build_quietly(resort, folder):
    """build, for one of many: what it prints only when it fails, as (resort, seconds, error)."""
    said, start = io.StringIO(), time.time()
    try:
        with contextlib.redirect_stdout(said):
            build(resort, folder)
        return resort, time.time() - start, None
    except Exception as err:
        # Half a pack is worse than none: without meta.json the viewer draws the land as before.
        shutil.rmtree(pathlib.Path(folder) / resort)
        return resort, time.time() - start, f"{type(err).__name__}: {err}"


def up_to_date(resort, folder):
    """Whether its pack is there, for about the outline it has now. A small change can wait: the viewer goes by the pack's box."""
    meta = pathlib.Path(folder) / resort / "meta.json"
    if not meta.exists():
        return False
    meta = json.loads(meta.read_text())
    was = meta.get("box")
    (w, s, e, n), _, scale, _ = frame(resort)
    # An elongated resort's from before they were cut.
    if was and "farHalfM" not in meta and "cutM" not in meta and min(cut_round(was, scale, meta["halfM"])) < meta["halfM"]:
        return False
    return bool(was) and all(abs(a - b) / 360 * k < MOVED_M for a, b, k in zip(was, (w, s, e, n), (scale, EARTH, scale, EARTH)))


def build_all(folder, jobs):
    todo = [r for r in outlines() if not up_to_date(r, folder)]
    print(f"{len(todo)} packs to make, of {len(outlines())} resorts", flush=True)
    failed = []
    with concurrent.futures.ProcessPoolExecutor(jobs) as pool:
        for i, done in enumerate(concurrent.futures.as_completed([pool.submit(build_quietly, r, folder) for r in todo]), 1):
            resort, seconds, error = done.result()
            print(f"{i}/{len(todo)} {resort} {seconds:.0f} s" + (f" FAILED {error}" if error else ""), flush=True)
            if error:
                failed.append(resort)
    if failed:
        raise SystemExit(f"{len(failed)} failed (run it again to retry them): {', '.join(failed)}")


def main():
    args = argparse.ArgumentParser()
    args.add_argument("resort", nargs="?")
    args.add_argument("--all", action="store_true")
    args.add_argument("--jobs", type=int, default=6)
    args.add_argument("--out", required=True)
    args.add_argument("--horizon", action="store_true")
    args = args.parse_args()
    if args.all == bool(args.resort) or (args.all and args.horizon):
        raise SystemExit("give a resort, or --all (without --horizon)")
    if args.all:
        build_all(args.out, args.jobs)
    else:
        build(args.resort, args.out, args.horizon)


if __name__ == "__main__":
    main()
