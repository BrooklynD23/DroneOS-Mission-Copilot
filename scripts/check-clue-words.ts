// Fails when text a user can see claims a person was found, or when it read no
// files at all. Run: pnpm exec tsx scripts/check-clue-words.ts
import { globSync, readFileSync } from "node:fs";
import { findBanned } from "../src/lib/clues/words";

// Screen, report and export strings, and the committed data the app shows.
const FILES = [
  "src/{app,components,lib}/**/*.{ts,tsx,css}",
  "src/{data,lib}/**/*.json",
  // The exporters' strings. Not the pattern compilers: their warnings use
  // "target" for a goal height or coverage share.
  "engine/crates/droneos-engine/src/export/**/*.rs",
  "public/{clues,experiments,replays,sites,sim-runs}/**/*.{json,jsonl}",
];

let failed = 0;
const files = FILES.flatMap((pattern) => globSync(pattern)).filter(
  (f) =>
    !f.endsWith(".test.ts") &&
    !f.includes("/engine/pkg/") &&
    // The list of banned words itself.
    f !== "src/lib/clues/words.ts",
);
for (const file of files) {
  for (const { word, text } of findBanned(file, readFileSync(file, "utf8"))) {
    failed++;
    console.error(
      `${file}: banned wording "${word}" in ${JSON.stringify(text.slice(0, 120))}`,
    );
  }
}
if (files.length === 0) console.error("No files were scanned.");
if (failed > 0 || files.length === 0) process.exitCode = 1;
else console.log(`Clue wording: ${files.length} files, nothing banned.`);
