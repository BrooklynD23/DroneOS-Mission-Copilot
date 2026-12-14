# HUMAN-09 — Build the Yosemite site pack (first real site)

Needed for: real-terrain demos and E2/E3 runs on the first real site (PLAN-10 D22). Run after WAVE-10, which ships the tooling (T10.1, T10.5). CI never downloads this data; you build the pack once and commit it.

**Simulation only.** Flying a drone in Yosemite (or any national park) is prohibited without the superintendent's written approval (NPS RM-60 ch. 12, 36 CFR 1.5). The pack's `regulatory` block makes the app and every export say so.

## Site

Yosemite, Tenaya Canyon mouth / Mirror Lake / base of Half Dome's north-west face. Box: SW 37.733 N, 119.575 W; NE 37.751 N, 119.552 W (about 2 × 2 km). Ground station for link tests: Curry Village. Pack id: `yosemite-tenaya`. To use another park, change the box and the pack id; nothing else changes.

## Steps

1. **Bare-earth DEM (1 m).** In [The National Map downloader](https://apps.nationalmap.gov/downloader/), draw the box, tick *Elevation Products (3DEP) → 1 meter DEM*, and download the GeoTIFF tiles from project `CA_YosemiteNP_2019`. Check the licence on the record you download (USGS says public domain; a mirror record says CC BY 4.0).
2. **Lidar point cloud.** Same box, tick *Lidar Point Cloud (LPC)*, same 2019 project; download the LAZ tiles that cover the box (expect several hundred MB).
3. **Scanned map.** In [topoView](https://ngmdb.usgs.gov/topoview/), open the box and download the US Topo 7.5′ quadrangle(s) as GeoTIFF. The box crosses 37°45′ N, so it likely needs two quads; confirm in topoView. Optional: a historical scan of the same quads for an older-map layer. The NPS Harpers Ferry Center park map is public domain too, but is probably not georeferenced (RESEARCH-04 §G), so it isn't used for draping.
4. **Orthoimagery.** Download the latest NAIP (60 cm) for the box from [EarthExplorer](https://earthexplorer.usgs.gov/) (*Aerial Imagery → NAIP*), free USGS login.
5. **Park boundary.** Download *Administrative Boundaries of National Park System Units* from [data.gov](https://catalog.data.gov/dataset/administrative-boundaries-of-national-park-system-units-national-geospatial-data-asset-ngd-48118) (CC0).
6. **Build.** Run the exact command recorded in `docs/sites/yosemite-tenaya.md` (written by T10.5). It writes `public/sites/yosemite-tenaya/{site.json, terrain.json, surface.json, display/*.jpg, ATTRIBUTION.md}`.
7. Record each file's source, download date and licence in `docs/sites/yosemite-tenaya.md`, then commit the pack.

## Verification

```bash
pnpm vitest run src/lib/sites.test.ts && \
python3 -c "import json;s=json.load(open('public/sites/yosemite-tenaya/site.json'));assert s['regulatory']['flight_prohibited'];print('ok')" && \
du -k public/sites/yosemite-tenaya/terrain.json
```

Expect `ok` and a terrain file under 2 MB (2048 KB).
