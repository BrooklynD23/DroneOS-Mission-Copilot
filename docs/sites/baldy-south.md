# Site pack `baldy-south`: Mt. Baldy, south side

**Plan only.** The route on this site has not been flown in the physics simulator, and it assumes calm air. Nothing here says that flying there is legal or safe. **Wilderness boundary: not checked** ([HUMAN-11](../HUMAN-11-baldy-extras.md)).

## Box

SW 34.2620 N, 117.6480 W; NE 34.2800 N, 117.6263 W (about 2 x 2 km). Home 34.2645, -117.6290. Far end of the route 34.2760, -117.6400. The terrain reaches 100 m past the box on every side.

## Source

| Layer | Product | File | Download date | Licence |
|---|---|---|---|---|
| Bare-earth DEM | USGS 3DEP 1/3 arc-second, tile `n35w118` (heights in metres, NAVD88) | `USGS_13_n35w118.tif`, 422,435,036 bytes, SHA-256 `7e660831c5b6a2a6b7ded4215886df8ad393f4303500086880350cd94badf986` | 2026-12-25 | public domain |

From the public bucket: `https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/13/TIFF/current/n35w118/USGS_13_n35w118.tif`. The bucket's `current` file can be replaced by USGS, so a later download may differ. The tile is not committed.

## Build

From the repo root, with the tile saved as `data/baldy/n35w118.tif` (do not commit that directory):

```bash
uv run --project sim python -m droneos_sim.world.pack \
  --name baldy-south --title "Mt. Baldy south" \
  --bbox 34.2620 -117.6480 34.2800 -117.6263 --home 34.2645 -117.6290 --cell-m 5 \
  --dem data/baldy/n35w118.tif \
  --dem-source "USGS 3DEP 1/3 arc-second DEM, tile n35w118" --dem-licence "public domain" \
  --downloaded 2026-12-25 \
  --out public/sites/baldy-south
```

`terrain.json` came out at 1,540,205 bytes (the limit is 2 MB). The pack has no buildings and no canopy surface.

## Hand changes

`pack` writes its own defaults, so these were edited by hand afterwards. **Re-running `pack` undoes them.**

| File | Change | Why |
|---|---|---|
| `site.json` | `ceiling_m` 120 to 900 | Height above home; the far end is about 600 m higher |
| `site.json` | `agl_band_m` [5, 120] to [20, 120] | Height above the ground |
| `site.json` | attribution line "Wilderness boundary: not checked" added | The boundary has not been looked up |
| `ATTRIBUTION.md` | the same line, and a pointer to this page | |

## Route and known answers

```bash
pnpm exec tsx scripts/make-baldy.ts   # writes src/lib/llm/fixtures/baldy-south.json
pnpm exec biome format --write src/lib/llm/fixtures/baldy-south.json
pnpm exec tsx scripts/check-baldy.ts  # validates the four cases
```

The route is made by the script, not by a model: 12 points on a straight line from home to the far end, 60 m above the ground, at 10 m/s. The plan then flies straight home; the repair goes back over the same points. In replay mode the app heads the change list "Recorded repair, round 1".

Scenario values are **demo values** `[assumption]`: 120 Wh battery, 350 W cruise power, 20% reserve. Computed by the validator from them (flight model: cruise, one climb and descent; calm air):

| Route | Battery | Result |
|---|---|---|
| straight home | 77 Wh | `battery`, `agl_ceiling` |
| straight home | 120 Wh | `agl_ceiling` only (219.4 m above ground), 30.9% left |
| back the same way | 77 Wh | `battery` only |
| back the same way | 120 Wh | no violation, 30.9% left |

Both routes are 3,260 m and 853 s in this model. On this site the app also draws the leg home, which is not one of the route's waypoints: in 3D at the height the validator checks, and on the 2D map only while the validator flags it, beside the way out (the two share a ground track). Export is off.

The replay in the app is shorter and reads the battery too high, so on this site the app shows the validator's figure instead.
