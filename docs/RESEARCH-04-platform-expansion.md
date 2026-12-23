# RESEARCH-04 — Platform expansion: versions, licences, sim facts, inspirations, spike

Checked 2026-12-14 on crates.io, PyPI, npm and official docs (researcher agent + spike). `UNVERIFIED` means no primary source was read; do not pin or claim it until checked.

## A. Rust and Python

| Item | Latest stable | Licence | Link | Note |
|---|---|---|---|---|
| wasm-bindgen / wasm-bindgen-cli | 0.2.130 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/wasm-bindgen) | CLI MSRV 1.86; used directly instead of wasm-pack |
| serde / serde_json | 1.0.230 / 1.0.157 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/serde) | |
| pyo3 | 0.30.1 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/pyo3) | `abi3-py312` feature exists ([docs](https://pyo3.rs/latest/building-and-distribution/multiple-python-versions.html)) |
| maturin | 1.16.0 | MIT OR Apache-2.0 | [PyPI](https://pypi.org/project/maturin/) | |
| geo | 0.34.0 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/geo) | MSRV 1.90 |
| i_overlay | 9.3.0 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/i_overlay) | Polygon booleans |
| rstar | 0.14.0 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/rstar) | R-tree |
| geographiclib-rs | 0.2.7 | MIT | [crates.io](https://crates.io/crates/geographiclib-rs) | Latest per `cargo search` (checked 2026-12-23); geodesics, for long corridors in WAVE-09 |
| parry3d | 0.31.1 | Apache-2.0 | [crates.io](https://crates.io/crates/parry3d) | |
| nalgebra | 0.35.0 | Apache-2.0 | [crates.io](https://crates.io/crates/nalgebra) | |
| rayon | 1.12.0 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/rayon) | |
| mavlink | 0.21.0 | MIT/Apache-2.0 | [crates.io](https://crates.io/crates/mavlink) | |
| proptest | 1.12.0 | MIT OR Apache-2.0 | [crates.io](https://crates.io/crates/proptest) | |
| wasm-opt (crate) | 0.133.0 | MIT/Apache-2.0 | [crates.io](https://crates.io/crates/wasm-opt) | Binaryen version UNVERIFIED; not needed yet (`wasm-bindgen --remove-name-section` suffices) |

wasm-pack: the rustwasm GitHub org was archived ([Rust blog, 2025-07-21](https://blog.rust-lang.org/inside-rust/2025/07/21/sunsetting-the-rustwasm-github-org)); wasm-pack moved to [wasm-bindgen/wasm-pack](https://github.com/wasm-bindgen/wasm-pack), status after the move UNVERIFIED. Decision: `wasm-bindgen-cli` directly.

## B. Web and 3D

| Item | Latest | Licence | Link | Note |
|---|---|---|---|---|
| maplibre-gl | 6.22.0 | BSD-3-Clause | [npm](https://www.npmjs.com/package/maplibre-gl) | |
| three | 0.187.0 (r187) | MIT | [npm](https://www.npmjs.com/package/three) | `WebGPURenderer` defaults to WebGPU with WebGL 2 fallback ([docs](https://threejs.org/docs/pages/WebGPURenderer.html)); production readiness UNVERIFIED |
| 3d-tiles-renderer | 0.5.4 | Apache-2.0 | [GitHub](https://github.com/NASA-AMMOS/3DTilesRendererJS) | three.js, Babylon.js, PlayCanvas |
| @react-three/fiber | 9.8.2 | MIT | [npm](https://www.npmjs.com/package/@react-three/fiber) | Not planned (components stay props-only; scene code in `src/lib/view3d`) |
| deck.gl | 9.4.2 | MIT | [npm](https://www.npmjs.com/package/deck.gl) | Rejected (PLAN-11 §9) |
| cesium | 1.148.1 | Apache-2.0 | [npm](https://www.npmjs.com/package/cesium) | Rejected; ion terms UNVERIFIED |

Google Photorealistic 3D Tiles ([policies](https://developers.google.com/maps/documentation/tile/policies)): must not "pre-fetch, index, store, or cache any Content" beyond the stated conditions and must respect `max-age`; overlays allowed only "as long as the 3D objects aren't extracted, traced, or otherwise derived by hand or machine"; no "non-visualization use cases, such as: Image analysis, Machine interpretation, Offline uses"; all attributions shown in a line. EEA terms differ. → Display only; never planning input.

## C. Data

| Item | Finding | Link | Status |
|---|---|---|---|
| Copernicus GLO-30 | AWS `copernicus-dem-30m`, eu-central-1, `--no-sign-request`, free under the Copernicus licence | [registry](https://registry.opendata.aws/copernicus-dem/) | Licence text UNVERIFIED; view service restricted from 2026-07-28 to Contributing Missions users ([notice](https://dataspace.copernicus.eu/node/4044)), AWS impact UNVERIFIED |
| USGS 3DEP | Public domain; `usgs-lidar-public` (EPT, no account) | [registry](https://registry.opendata.aws/usgs-lidar/) | |
| Overture buildings | ODbL; attribution "© OpenStreetMap contributors…"; `height` in metres, `num_floors` | [attribution](https://docs.overturemaps.org/attribution/), [schema](https://docs.overturemaps.org/schema/reference/buildings/building/) | |
| OSM | `building:levels`, ×3 m per level is the usual renderer default; `height` wins | [wiki](https://wiki.openstreetmap.org/wiki/Key:building:levels) | |

## D. Simulation

| Item | Finding | Link |
|---|---|---|
| PX4 | **v1.18.0** stable (2026-11-24); repo now pins it (was `v1.18.0-rc1`) | [releases](https://github.com/PX4/PX4-Autopilot/releases); Docker Hub tag `px4io/px4-sitl-gazebo:v1.18.0` confirmed 2026-12-14 (also `-amd64`, `-arm64`) |
| Failure injection | `SYS_FAILURE_EN`; `failure <component> <type> [-i n]`; gyro/accel off/stuck/wrong/garbage/drift; gps off/stuck/wrong; battery off/wrong; motor off/wrong (needs `CA_FAILURE_MODE`); esc off/wrong; mag, baro off/stuck | [docs](https://docs.px4.io/main/en/debug/failure_injection.html) |
| Lost link | `NAV_DLL_ACT` (Disabled, Hold, Return, Land, Disarm, Terminate), `COM_DL_LOSS_T`; defaults UNVERIFIED for v1.18 | [safety](https://docs.px4.io/main/en/config/safety.html) |
| Position / GNSS loss | `COM_POS_FS_ACT`, `COM_GNSSLOSS_ACT` (default warning only) | same |
| Gazebo | v1.18 docs: Harmonic default on 22.04; Harmonic/Ionic/Jetty on 24.04 | [PX4 gz](https://docs.px4.io/v1.18/en/sim_gazebo_gz/) |
| OpenVINS | GPL-3.0 (from README) | [GitHub](https://github.com/rpng/open_vins) |
| Pegasus / Isaac Sim | Pegasus BSD-3, v5.1.0 for Isaac Sim 5.1 (UNVERIFIED); Isaac Sim docs: RTX 4080, 16 GB VRAM minimum | [requirements](https://docs.isaacsim.omniverse.nvidia.com/latest/installation/requirements.html) |

## E. Inspirations and regulation

| Product | Mission types | Link |
|---|---|---|
| DJI Pilot 2 / Terra | Waypoint, Mapping, Oblique, Linear/Strip; Terra adds Corridor, Detailed Inspection (Pilot 2 names UNVERIFIED) | [DJI SDK forum](https://sdk-forum.dji.net/hc/en-us/articles/12560010128153) |
| DJI WPML | KMZ with `wpmz/template.kml` + `waylines.wpml` | [overview](https://developer.dji.com/doc/cloud-api-tutorial/en/api-reference/dji-wpml/overview.html) |
| QGroundControl | `.plan` JSON (`fileType`, `geoFence`, `mission`, `rallyPoints`, `version: 1`); complex items `survey` v5, `CorridorScan` v2, `StructureScan` v2 | [plan format](https://docs.qgroundcontrol.com/master/en/qgc-dev-guide/file_formats/plan.html) |
| UgCS | Area scan, Photogrammetry, Vertical (facade) scan, Corridor | [manual](https://manuals-ugcs.sphengineering.com/docs/vertical-scan) |
| Pix4Dcapture Pro | Grid, Double Grid, Circular, Free Flight | [support](https://support.pix4d.com/hc/en-us/articles/8945986694301) |
| Auterion Mission Control | Survey, Corridor Scan, Waypoint with POI | [docs](https://docs.auterion.com/vehicle-operation/auterion-mission-control/ui-breakdown/plan/plan-tools/survey-patterns) |
| ArcGIS Site Scan | Panorama, Vertical Scan, Crosshatch, Area, Perimeter, Corridor | [Esri](https://www.esri.com/en-us/arcgis/products/arcgis-reality/products/site-scan-for-arcgis) |
| Litchi | Waypoints with POI focus; orbits as waypoint paths | [forum](https://forum.flylitchi.com/t/insert-an-orbit-around-the-poi-into-a-mission/13051) |
| Skydio 3D Scan, DroneDeploy | Flight-type names UNVERIFIED | — |
| FAA Part 108 (BVLOS) | Not final as of 2026-12-14; congressional deadline 2026-12-07 missed (secondary source) | [uavcoach](https://uavcoach.com/faa-misses-part-108-deadline/) |
| Part 107 lost-link | No explicit provision found; UNVERIFIED | — |

## F. Engine spike measurements (2026-12-14, this container, Node 22, Python 3.12)

| Check | Command | Result |
|---|---|---|
| Unit + property + parity | `cd engine && cargo test` | 14 passed |
| Lint | `cargo clippy --all-targets -p droneos-engine -- -D warnings` | clean |
| WASM parity + bench | `pnpm exec tsx engine/spike/smoke.ts` | parity 100/100; validate 100 fixtures TS 5.66 ms vs WASM 2.13 ms; 1 km² terrain survey 462 wps in 5.83 ms |
| Python parity + bench | `uv run … python engine/spike/smoke.py` | parity 100/100; bad spec → `ValueError`; 1 km² flat survey 0.017 ms |
| WASM size | `wasm-bindgen --remove-name-section …` | 209,781 B raw, 80,782 B gzip |
| Turf concave check | probe script | `booleanWithin` correctly rejects legs crossing a notch (no TS bug) |

## G. First real site: national park (2026-12-14)

| Item | Finding | Link |
|---|---|---|
| 3DEP 1 m DEM + lidar point cloud | Sample boxes returned 1 m DEM and LPC in: Zion (2016 QL1/QL2), Yosemite (`CA_YosemiteNP_2019`), Grand Canyon (2019, plus NW 2026-10), Great Smoky Mountains (2016/2018), Rocky Mountain (2020/2021). Mount Rainier only partial (LPC 2007–08). Coverage beyond the sample boxes UNVERIFIED | [TNM products API](https://tnmaccess.nationalmap.gov/api/v1/products) |
| 3DEP licence | "Free of charge and without use restrictions" (public domain); one data.gov mirror record says CC BY 4.0 (OpenTopography host), so check the record used | [USGS](https://www.usgs.gov/3d-elevation-program/about-3dep-products-services), [data.gov](https://catalog.data.gov/dataset/1-meter-digital-elevation-models-dems-usgs-national-map-3dep-downloadable-data-collection) |
| Canopy | LAZ keeps all returns, so DSM (first return) − DTM gives canopy height; no national 3DEP DSM product found (UNVERIFIED) | [LPC record](https://catalog.data.gov/dataset/lidar-point-cloud-usgs-national-map-3dep-downloadable-data-collection) |
| Scanned maps | US Topo (2009+) and historical topo scans (1884–2006) free via topoView as GeoPDF/GeoTIFF/JPEG/KMZ; georeferenced; public domain | [topoView](https://ngmdb.usgs.gov/topoview/about/), [USGS copyright](https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits) |
| NPS park maps (Harpers Ferry Center) | Public domain, ~1,000 free as JPEG/PDF/Adobe files; georeferencing UNVERIFIED (likely plain PDFs); no NPS seal or implied endorsement | [NPS cartography](https://www.nps.gov/carto/app/), [HFC](https://npgallery.nps.gov/HFC/About) |
| NPS drone rule | Policy Memo 14-05 rescinded 2024-10-01 and moved to RM-60 ch. 12: each park compendium prohibits launching, landing or operating uncrewed aircraft except with the superintendent's written approval (36 CFR 1.5); no 2025–26 change found | [RM-60 ch. 12](https://www.nps.gov/subjects/aviation/upload/RM60_Chapter-12_Uncrewed-Aircraft-Systems-508-signed.pdf), [NPS article](https://www.nps.gov/articles/uncrewed-aircraft-in-the-national-parks.htm) |
| NAIP | 60 cm since 2019 (some states 30 cm), leaf-on, ~3-year cycle; public domain with credit requested; per-park coverage UNVERIFIED (statewide, so likely) | [USGS EROS](https://www.usgs.gov/centers/eros/science/usgs-eros-archive-aerial-photography-national-agriculture-imagery-program-naip), [GEE catalog](https://developers.google.com/earth-engine/datasets/catalog/USDA_NAIP_DOQQ) |
| Google 3D Tiles outside cities | "3D terrain data is available worldwide"; 3D surface (buildings, trees) only in highlighted areas, so parks likely get terrain + imagery only (reading, UNVERIFIED per park) | [coverage](https://developers.google.com/maps/documentation/javascript/3d/coverage) |
| NPS open data | Boundaries CC0 on data.gov; trails/roads as US government works (per-dataset UNVERIFIED); cultural-resource data needs permission | [NPS open data](https://public-nps.opendata.arcgis.com/), [boundaries](https://catalog.data.gov/dataset/administrative-boundaries-of-national-park-system-units-national-geospatial-data-asset-ngd-48118), [map services](https://mapservices.nps.gov/arcgis/rest/services/NationalDatasets) |
| Pick | **Yosemite, Tenaya Canyon mouth / Mirror Lake / base of Half Dome**, box SW 37.733 N, 119.575 W; NE 37.751 N, 119.552 W (inside the 11SKB lidar tiles the API returned). Zion has better lidar (QL1) but little canopy; the Smokies have canopy but no walls | research agent, 2026-12-14 |

## H. World pipeline Python pins (WAVE-10 T10.1)

Versions, licences and release dates from the PyPI JSON API, checked 2026-12-23. All four resolve and install on Linux x86_64, Python 3.12 (`uv sync --project sim`); `laspy` and `lazrs` are installed but unused until T10.5, `pyproj` is not imported by T10.1.

| Package | Pin | Released | Licence (PyPI) | Use | Link |
|---|---|---|---|---|---|
| numpy | 2.5.4 | (already pinned in WAVE-08) | — | Grids | [PyPI](https://pypi.org/project/numpy/) |
| rasterio | 1.5.2 | 2026-09-30 | BSD-3-Clause | GeoTIFF read, warp, void fill (bundles GDAL) | [PyPI](https://pypi.org/project/rasterio/) |
| pyproj | 3.8.0 | 2026-09-05 | MIT | Projections | [PyPI](https://pypi.org/project/pyproj/) |
| laspy | 2.7.0 | 2026-01-14 | BSD-2-Clause | LAS/LAZ reading | [PyPI](https://pypi.org/project/laspy/) |
| lazrs | 0.9.0 | 2026-11-16 | MIT | LAZ decompression backend for laspy | [PyPI](https://pypi.org/project/lazrs/) |

## Open items

1. Read the Copernicus licence text; check the July 2026 change against AWS access.
2. Confirm `NAV_DLL_ACT` / `COM_DL_LOSS_T` defaults for v1.18.
3. Pin MapLibre draw tooling in WAVE-12 (Geoman has a MapLibre build; version UNVERIFIED). **Pinned 2026-12-23 (T12.1):** `terra-draw 1.41.0` + `terra-draw-maplibre-gl-adapter 1.5.0` (both MIT, npm registry). Geoman for MapLibre was not evaluated.
