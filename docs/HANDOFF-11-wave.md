# Hand-off: WAVE-11 (LLM spec, API v2, exporters, review UI), 2026-12-23

## Done
- Claude writes a typed spec (or raw waypoints); the server compiles and validates it on the engine. Zero-key replay mode still works.
- QGC `.plan` and DJI KMZ export, only for an approved mission with no violations.
- E1 preregistration (`EXP-01`) and 60 frozen prompts. **Not run:** there is no API key, and no results file exists.

## Open
- QGC `.plan` field names matched the official QGroundControl source in review; no file has been opened in QGC. DJI WPML names are unverified.
- `.plan` labels sit in an extra `notes` key that QGC probably does not show.
- Raw-waypoint missions have no export. The engine's `exportMission` does not itself check approval.
- Area editing is allowed only before planning.
- E1 prompts were written by an agent; the owner should review them before the first run.
- A console 404 for the optional `surface.json` appears on edit.
- Next.js 16.4.1: `pnpm build` stops on its security notice on alternate runs. Upgrade awaits the owner.
