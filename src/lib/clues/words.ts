// Wording no user may be shown: it claims more than a colour match can.
// What this cannot see: words put together from variables or fetched while the app
// runs, words in pictures, other languages, synonyms not listed here, a word split
// inside itself by tags, and files the script does not scan.
import ts from "typescript";

const WHO =
  "(?:persons?|people|hikers?|subjects?|climbers?|child|children|man|men|woman|women|someone|somebody|bod(?:y|ies))";
const DONE = "(?:found|located|detected|spotted|identified|sighted)";
const GAP = "[\\s_-]+";

export const BANNED = new RegExp(
  [
    "\\b(?:victims?|targets?|survivors?|casualt(?:y|ies))\\b",
    // "hiker found", "persons were located"
    `\\b${WHO}${GAP}(?:(?:has|have|had|was|were|is|are|been|being)${GAP})*${DONE}\\b`,
    // "found a person", "located the missing hiker"
    `\\b${DONE}${GAP}(?:(?:a|an|the|one|two|this|your|missing|lost|\\d+)${GAP})*${WHO}\\b`,
  ].join("|"),
  "i",
);

export const bannedIn = (text: string): string | undefined =>
  BANNED.exec(text.replace(/&nbsp;|&#160;/g, " "))?.[0];

const jsonStrings = (v: unknown): string[] =>
  typeof v === "string"
    ? [v]
    : typeof v === "object" && v !== null
      ? Object.values(v).flatMap(jsonStrings)
      : [];

/**
 * The text of one file that could reach a user: JSX text and string literals of
 * TypeScript (not names, types, comments or import paths), JSON values, Rust strings.
 */
export function userText(file: string, source: string): string[] {
  if (/\.jsonl?$/.test(file))
    return source
      .split(file.endsWith("l") ? "\n" : /(?!)/)
      .filter((part) => part.trim() !== "")
      .flatMap((part) => jsonStrings(JSON.parse(part)));
  if (file.endsWith(".rs"))
    return [...source.matchAll(/\/\/[^\n]*|"((?:\\.|[^"\\])*)"/g)].flatMap(
      (m) => (m[1] === undefined ? [] : [m[1]]),
    );
  const out: string[] = [];
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const walk = (node: ts.Node): void => {
    // Module paths and type names are code.
    if (ts.isImportDeclaration(node) || ts.isLiteralTypeNode(node)) return;
    if (
      ts.isStringLiteralLike(node) ||
      ts.isJsxText(node) ||
      ts.isTemplateHead(node) ||
      ts.isTemplateMiddle(node) ||
      ts.isTemplateTail(node)
    ) {
      const text = ts.isJsxText(node) ? node.text.trim() : node.text;
      if (text !== "") out.push(text);
    }
    ts.forEachChild(node, walk);
  };
  walk(tree);
  return out;
}

const isMarkup = (n: ts.Node) => ts.isJsxElement(n) || ts.isJsxFragment(n);
const isPlus = (n: ts.Node) =>
  ts.isBinaryExpression(n) && n.operatorToken.kind === ts.SyntaxKind.PlusToken;

/** Every literal under a node, in reading order; attributes are not running text. */
function pieces(node: ts.Node): string[] {
  if (ts.isJsxAttributes(node)) return [];
  if (
    ts.isStringLiteralLike(node) ||
    ts.isJsxText(node) ||
    ts.isTemplateHead(node) ||
    ts.isTemplateMiddle(node) ||
    ts.isTemplateTail(node)
  )
    return [node.text];
  const out: string[] = [];
  node.forEachChild((child) => {
    out.push(...pieces(child));
  });
  return out;
}

/** Text a reader sees as one, though the source holds it in pieces. */
export function joinedText(file: string, source: string): string[] {
  if (file.endsWith(".css"))
    return [
      ...source
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .matchAll(
          /\bcontent\s*:((?:\s*(?:"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'))+)/g,
        ),
    ].map((m) =>
      [...(m[1] ?? "").matchAll(/"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'/g)]
        .map((part) => part[1] ?? part[2])
        .join(""),
    );
  if (!/\.tsx?$/.test(file)) return [];
  const out: string[] = [];
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const walk = (node: ts.Node): void => {
    // Markup puts a space between its parts; "+" and templates do not.
    const gap = isMarkup(node)
      ? " "
      : isPlus(node) || ts.isTemplateExpression(node)
        ? ""
        : undefined;
    if (gap !== undefined)
      out.push(pieces(node).join(gap).replace(/\s+/g, " "));
    ts.forEachChild(node, walk);
  };
  walk(tree);
  return out;
}

/** Every banned wording a file could show, whole or in pieces. */
export function findBanned(
  file: string,
  source: string,
): { word: string; text: string }[] {
  const texts = [
    ...(file.endsWith(".css") ? [] : userText(file, source)),
    ...joinedText(file, source),
  ];
  const found = new Map<string, string>();
  for (const text of texts) {
    const word = bannedIn(text);
    if (word && !found.has(word)) found.set(word, text);
  }
  return [...found].map(([word, text]) => ({ word, text }));
}
