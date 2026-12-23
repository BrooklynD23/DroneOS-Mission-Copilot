# Site pack `yosemite-tenaya`: Yosemite, Tenaya Canyon

**Simulation only.** Drones are prohibited in Yosemite without the superintendent's written approval (NPS RM-60 ch. 12; 36 CFR 1.5). The pack's `regulatory` block records this.

Download steps: [HUMAN-09](../HUMAN-09-build-yosemite-site-pack.md). The pack is **not built yet**; no source file has been downloaded.

## Box

SW 37.733 N, 119.575 W; NE 37.751 N, 119.552 W (about 2 x 2 km). Pack id `yosemite-tenaya`. The box crosses 37.75 N, a 7.5-minute quad edge.

## Sources (fill in after downloading)

| Layer | Product | File names | Download date | Licence on the record |
|---|---|---|---|---|
| Bare-earth DEM | 3DEP 1 m, project `CA_YosemiteNP_2019` | _owner_ | _owner_ | _owner_ |
| Lidar points (LAZ) | 3DEP LPC, same project | _owner_ | _owner_ | _owner_ |
| Orthoimagery | NAIP | _owner_ (with image year) | _owner_ | _owner_ |
| Scanned map | US Topo 7.5' quads (topoView) | _owner_ (quad names, edition) | _owner_ | _owner_ |
| Park boundary (reference only, not read by any command) | NPS unit boundaries (data.gov) | _owner_ | _owner_ | _owner_ |

## Build

Run from the repo root. Put the downloads under `data/yosemite/` in the folders `dem/`, `lpc/`, `naip/` and `topo/`, and do not commit that directory. In the commands, replace each `YYYY-MM-DD` with that download's date and check that each `--licence` matches the record you downloaded.

```bash
uv sync --project sim

# 1. One DEM file (also fine with a single tile). The tiles must share one CRS.
uv run --project sim python -c "
from pathlib import Path
from rasterio.merge import merge
merge(sorted(Path('data/yosemite/dem').glob('*.tif')), dst_path='data/yosemite/dem.tif')
"

# 2. Terrain at 5 m (keeps terrain.json under the 2 MB cap)
uv run --project sim python -m droneos_sim.world.pack \
  --name yosemite-tenaya --title "Yosemite, Tenaya Canyon" \
  --bbox 37.733 -119.575 37.751 -119.552 --cell-m 5 \
  --dem data/yosemite/dem.tif \
  --dem-source "USGS 3DEP 1 m DEM, CA_YosemiteNP_2019" --dem-licence "public domain" \
  --downloaded YYYY-MM-DD \
  --out public/sites/yosemite-tenaya

# 3. Canopy surface (adds surface.json and the regulatory block)
uv run --project sim python -m droneos_sim.world.canopy \
  --pack public/sites/yosemite-tenaya \
  --source "USGS 3DEP lidar point cloud, CA_YosemiteNP_2019" --licence "public domain" \
  --downloaded YYYY-MM-DD \
  data/yosemite/lpc/*.laz

# 4. Orthoimagery
uv run --project sim python -m droneos_sim.world.display \
  --pack public/sites/yosemite-tenaya --id naip --kind orthoimagery \
  --source "USDA NAIP orthoimagery" --licence "public domain, credit requested" \
  --downloaded YYYY-MM-DD \
  data/yosemite/naip/*.tif

# 5. Scanned topo map
uv run --project sim python -m droneos_sim.world.display \
  --pack public/sites/yosemite-tenaya --id topo --kind scanned_topo --trim-collar \
  --source "USGS US Topo 7.5-minute quadrangle" --licence "public domain" \
  --downloaded YYYY-MM-DD \
  data/yosemite/topo/*.tif
```

The pack has no buildings (`buildings.json` is empty) and its home is the centre of the box. `pack` accepts `--home LAT LON` to move it (inside the box only).

Step 2 alone does not write the `regulatory` block, so always run step 3. Re-running step 2 rewrites `site.json`: run steps 3 to 5 again afterwards.

## If a step refuses

| Message | Meaning |
|---|---|
| `DEM does not cover the bbox plus margin` | A DEM tile is missing (the margin is 100 m) |
| `points cover N% of the box` | A LAZ tile is missing. If all are present (water, data gaps), lower `--min-coverage` (default 0.9); cells without points stay at bare earth |
| `check units and datum` | LAZ and DEM heights disagree. Both must be NAVD88 |
| `GeoTIFFs cover N% of the box` | An image tile or quad is missing |
| `not a file` / not recognised | The display and DEM steps read GeoTIFF only; convert other formats first |

## Verify

Run the commands in HUMAN-09 "Verification", check `du -k public/sites/yosemite-tenaya/surface.json` (under 2048), and look at both JPEGs.
