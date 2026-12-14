# HUMAN-08 — Google Map Tiles API key (optional, display only)

Needed for: the `PHOTOREAL DISPLAY ONLY` layer in the 3D view (WAVE-12 T12.3). Without it the toggle is hidden and everything else works.

## Rules you accept by adding the key ([policies](https://developers.google.com/maps/documentation/tile/policies), RESEARCH-04 §B)

- Display only. Planning never uses these tiles (enforced by an import-boundary test).
- No pre-fetching, storing or caching beyond HTTP `max-age`; no deriving or tracing geometry; no "non-visualization" use.
- Show all tile attributions in one line (the app does this).
- EEA accounts have different terms; check yours.

## Steps

1. In Google Cloud, create a project, enable **Map Tiles API**, create an API key.
2. Restrict the key: HTTP referrers = your Vercel domain(s) and `http://localhost:3000/*`; API restriction = Map Tiles API only.
3. Set a daily quota cap in the console.
4. Add `NEXT_PUBLIC_GOOGLE_TILES_KEY` to `.env.local` and to Vercel (Production + Preview). It is a public, referrer-restricted key, not a secret, but never commit it.

## Verification

```bash
test -n "$NEXT_PUBLIC_GOOGLE_TILES_KEY" && pnpm dev   # then open /, switch to 3D, the "Photoreal" toggle is visible
```
