# HUMAN-11 — Extras for the Baldy site (optional)

Blocks no wave. Until it is done, the pack says "Wilderness boundary: not checked" and has no aerial photo.

## Steps
1. **Wilderness boundary.** From the US Forest Service geodata site, download the National Wilderness Areas layer. Check whether the box 34.2620, -117.6480 to 34.2800, -117.6263 touches Sheep Mountain or Cucamonga Wilderness. Record the answer, the source and the date in `docs/sites/baldy-south.md`.
2. **Aerial photo.** Download NAIP for the box from [EarthExplorer](https://earthexplorer.usgs.gov/) (free login) and add it with the display step used for Yosemite.

## Verification
```bash
grep -Eq '^Wilderness checked: 20[0-9]{2}-[0-9]{2}-[0-9]{2}' docs/sites/baldy-south.md && echo ok
```
