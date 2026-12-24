# HUMAN-13 — Approve the shared messages

Needed before: WAVE-22. Do it **after** airframe-twin's WAVE-02 is built and after [HUMAN-10](HUMAN-10-shared-files.md).

## Steps
1. Read airframe-twin `docs/PROTOCOL.md` §9–10 as built.
2. In Studio HQ, copy `mission-link-0.1.schema.json` from airframe-twin `src/airframe_twin/schemas/` and commit it under `docs/technology/contracts/`.
3. Add a line at the end of `docs/INTERFACE-01-neurogenesis.md`: `**Shared messages approved <date>:** mission-link-0.1.schema.json`.

## Verification
Run from the repo root with Studio HQ and airframe-twin next to it.

```bash
H=${STUDIO_HQ:-../Neurogenesis-}/docs/technology/contracts; A=${AIRFRAME_TWIN:-../airframe-twin}; ok=1
grep -q '^\*\*Shared messages approved 20' docs/INTERFACE-01-neurogenesis.md || ok=0
for f in mission-link; do cmp -s "$H/$f-0.1.schema.json" "$A/src/airframe_twin/schemas/$f-0.1.schema.json" || ok=0; done
for f in mission-link/expected.json; do test -s "$A/examples/$f" || ok=0; done
test $ok = 1 && echo ok
```
