# HUMAN-12 — Choose the case studies and read their sources

Needed before: WAVE-25. Agents could not open these pages in their environment; they saw search extracts only.

## Steps
1. Choose cases from WAVE-25. Three are ready to build. The two under "later" need data first; choosing them puts them on the list, not in the wave.
2. Open each source listed in airframe-twin `docs/EXPLORATION.md` §9. For Zurich, read the official report. Correct anything that differs.
3. Write `docs/cases-approved.md`: one line per case, `- <id> | <url> | opened YYYY-MM-DD | <one-sentence lesson>`. No names or details of anyone lost or rescued.

## Verification
```bash
n=$(grep -Ec '^- [a-z-]+ \| https?://[^ ]+ \| opened 20[0-9]{2}-[0-9]{2}-[0-9]{2} \| .+' docs/cases-approved.md); test "$n" -ge 1 && test "$n" -le 5 && echo ok
```
