import { describe, expect, it } from "vitest";
import { bannedIn, EXCEPTIONS, findBanned, userText } from "./words";

describe("banned wording", () => {
  it.each(["Person found", "hiker  found", "Victims", "target", "a survivor"])(
    "flags %s",
    (text) => expect(bannedIn(text)).toBeTruthy(),
  );

  it("leaves honest wording alone", () => {
    expect(bannedIn("possible match: orange jacket")).toBeUndefined();
    expect(bannedIn("targeted")).toBeUndefined();
  });

  it("reads what a user can see, not the code", () => {
    const code = `
      import x from "./target";
      type T = Omit<X, "target">;
      const a = e.target.value;
      // the victim of a typo
      export const A = () => <p title="one survivor" data-x={a}>Person found {"here"} {\`at \${a} target\`}</p>;
    `;
    expect(userText("a.tsx", code)).toEqual([
      "one survivor",
      "Person found",
      "here",
      "at ",
      " target",
    ]);
    expect(userText("a.json", '{"target": ["hiker found", 3]}')).toEqual([
      "hiker found",
    ]);
    expect(userText("a.rs", 'let target = 1; // x\nfmt("no victim")')).toEqual([
      "no victim",
    ]);
  });
});

describe("near phrases and split text", () => {
  it.each([
    "persons found",
    "People found",
    "hikers found",
    "found a person",
    "found the missing hiker",
    "located 2 people",
    "Hiker located",
    "The hiker was located",
    "Subject found",
    "body found",
    "person detected",
    "Casualty",
    "casualties",
    "person-found",
    "person_found",
    "Person&nbsp;found",
  ])("flags %s", (text) => expect(bannedIn(text)).toBeTruthy());

  it.each([
    "Last seen within 300 m of home.",
    "Nothing matched here. That does not mean nothing is here.",
    "No subject in this list.",
    "Found 42% of the items.",
  ])("allows %s", (text) => expect(bannedIn(text)).toBeUndefined());

  it.each([
    ["tags", "a.tsx", "const A = () => <p><b>Person</b> found</p>;"],
    [
      "lines",
      "a.tsx",
      "const A = () => (\n <p>\n <b>Person</b>\n <i>found</i>\n </p>\n);",
    ],
    ["a space in braces", "a.tsx", 'const A = () => <p>Person{" "}found</p>;'],
    ["a choice", "a.tsx", 'const A = () => <p>Hiker {x ? "found" : ""}</p>;'],
    ["plus", "a.ts", 'const a = "Person " + "found";'],
    ["plus over three", "a.ts", 'const a = "Hiker" + " " + "located";'],
    // biome-ignore lint/suspicious/noTemplateCurlyInString: planted source code
    ["a template", "a.ts", 'const a = `Person ${""}found`;'],
    ["a fragment", "a.tsx", "const A = () => <>Subject <br /> found</>;"],
    ["css", "a.css", '.a::after { content: "Person found"; }'],
    ["css in pieces", "a.css", ".a::after { content: 'Person ' 'found'; }"],
    ["json", "a.json", '{"a": ["persons found"]}'],
    ["rust", "a.rs", 'fmt("hiker located")'],
  ])("reads across %s", (_, file, source) =>
    expect(findBanned(file, source)).not.toEqual([]),
  );

  it("does not join what a user never sees together", () => {
    const code = `
      const a = <p title="person">found nothing</p>;
      const b = ["person", "found"];
      .x { color: red }
    `;
    expect(findBanned("a.tsx", code)).toEqual([]);
    expect(findBanned("a.css", ".person { found: 1 }")).toEqual([]);
  });
});

describe("harmless text is left alone", () => {
  it.each([
    "Detected man-made structure",
    "No request body found",
    "Found a body of water",
    "Target altitude",
    "found the child element",
    "Sighted persons can use the map",
    "No people are detected",
  ])("allows %s", (text) => expect(bannedIn(text)).toBeUndefined());

  it("reads two block elements apart", () => {
    const code =
      "const A = () => <><h2>Items found</h2><p>Person detection is off</p></>;";
    expect(findBanned("a.tsx", code)).toEqual([]);
  });

  it.each([
    "<dl><dt>Hiker</dt><dd>located</dd></dl>",
    "<div><div>Person</div><div>found</div></div>",
    "<div><p>We found</p><p>person</p></div>",
    "<p>The <b>missing hiker</b> was found</p>",
  ])("still joins a claim split as %s", (markup) =>
    expect(findBanned("a.tsx", `const A = () => ${markup};`)).not.toEqual([]),
  );

  // An exception allows its own phrase, not a claim beside it.
  it.each([
    "No request body found, but person found",
    "Target altitude. Target found",
    "Found a body",
    "Found a child",
    "No people are detected; hiker located",
    "Sighted persons",
    "person-found",
    "found a man",
  ])("still flags %s", (text) => expect(bannedIn(text)).toBeTruthy());

  it("gives a reason for every exception", () => {
    expect(EXCEPTIONS.length).toBeLessThanOrEqual(8);
    for (const [, reason] of EXCEPTIONS)
      expect(reason.length).toBeGreaterThan(10);
  });
});
