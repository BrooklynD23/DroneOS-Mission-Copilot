# HUMAN-10 — Approve the weather files shared with Airframe Twin

Needed before: WAVE-20. Do it **after** airframe-twin's WAVE-01 is built: it produces the schemas and the example files. The messages for WAVE-22 are [HUMAN-13](HUMAN-13-shared-messages.md). INTERFACE-01 says any exchange between the two applications is opt-in and needs a new decision on both sides. This is DroneOS's side.

## Steps
1. Read airframe-twin `docs/PROTOCOL.md` §14 (P1–P3) and `docs/waves/README.md` (A1). Accept or change them.
2. In Studio HQ, copy from airframe-twin `src/airframe_twin/schemas/` and commit the approved schemas under `docs/technology/contracts/`: `conditions-0.1.schema.json`, `flight-decision-0.1.schema.json`.
3. Write the decision at the end of `docs/INTERFACE-01-neurogenesis.md`, starting with the line `**Shared files approved <date>:**` and the file names. The swarm interface itself does not change, and DroneOS results still do not count for NeuroGenesis.

## Verification
Run from the repo root with Studio HQ and airframe-twin next to it. It checks that the approval is written, that HQ holds the files airframe-twin built, and that the examples exist.

```bash
H=${STUDIO_HQ:-../Neurogenesis-}/docs/technology/contracts; A=${AIRFRAME_TWIN:-../airframe-twin}; ok=1
grep -q '^\*\*Shared files approved 20' docs/INTERFACE-01-neurogenesis.md || ok=0
for f in conditions flight-decision; do cmp -s "$H/$f-0.1.schema.json" "$A/src/airframe_twin/schemas/$f-0.1.schema.json" || ok=0; done
for f in weather/{go,no_go,cannot_tell}.{conditions,decision}.json; do test -s "$A/examples/$f" || ok=0; done
test $ok = 1 && echo ok
```
