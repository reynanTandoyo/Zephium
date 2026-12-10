/**
 * A small TeX-to-MathML converter for math in written mail (T-698): `$x^2$`
 * inline and `$$\frac{a}{b}$$` on its own line. It knows the common subset
 * (scripts, fractions, roots, Greek letters, operators, `\text`, `\left`/
 * `\right`) and writes everything else as plain identifiers, so any input
 * gives escaped, well-formed MathML. Mail clients that draw MathML (Apple
 * Mail, Thunderbird, Chromium-based readers) show the formula; the plain-text
 * part keeps the TeX source.
 */

/** Longest TeX source converted; longer math stays as written. */
export const MAX_TEX = 2000;
const MAX_DEPTH = 24;

const GREEK: Record<string, string> = {
  alpha: "α",
  beta: "β",
  gamma: "γ",
  delta: "δ",
  epsilon: "ε",
  varepsilon: "ε",
  zeta: "ζ",
  eta: "η",
  theta: "θ",
  vartheta: "ϑ",
  iota: "ι",
  kappa: "κ",
  lambda: "λ",
  mu: "μ",
  nu: "ν",
  xi: "ξ",
  pi: "π",
  varpi: "ϖ",
  rho: "ρ",
  sigma: "σ",
  tau: "τ",
  upsilon: "υ",
  phi: "φ",
  varphi: "φ",
  chi: "χ",
  psi: "ψ",
  omega: "ω",
  Gamma: "Γ",
  Delta: "Δ",
  Theta: "Θ",
  Lambda: "Λ",
  Xi: "Ξ",
  Pi: "Π",
  Sigma: "Σ",
  Upsilon: "Υ",
  Phi: "Φ",
  Psi: "Ψ",
  Omega: "Ω",
};

const OPERATORS: Record<string, string> = {
  cdot: "·",
  times: "×",
  div: "÷",
  pm: "±",
  mp: "∓",
  leq: "≤",
  le: "≤",
  geq: "≥",
  ge: "≥",
  neq: "≠",
  ne: "≠",
  approx: "≈",
  equiv: "≡",
  sim: "∼",
  propto: "∝",
  infty: "∞",
  sum: "∑",
  prod: "∏",
  int: "∫",
  oint: "∮",
  partial: "∂",
  nabla: "∇",
  to: "→",
  rightarrow: "→",
  leftarrow: "←",
  Rightarrow: "⇒",
  Leftarrow: "⇐",
  leftrightarrow: "↔",
  Leftrightarrow: "⇔",
  in: "∈",
  notin: "∉",
  subset: "⊂",
  subseteq: "⊆",
  supset: "⊃",
  supseteq: "⊇",
  cup: "∪",
  cap: "∩",
  forall: "∀",
  exists: "∃",
  neg: "¬",
  land: "∧",
  lor: "∨",
  ldots: "…",
  cdots: "⋯",
  dots: "…",
  circ: "∘",
  degree: "°",
  prime: "′",
  langle: "⟨",
  rangle: "⟩",
  lim: "lim",
  sin: "sin",
  cos: "cos",
  tan: "tan",
  log: "log",
  ln: "ln",
  exp: "exp",
  max: "max",
  min: "min",
};

const WORDS = new Set(["lim", "sin", "cos", "tan", "log", "ln", "exp", "max", "min"]);
const LARGE = new Set(["∑", "∏", "∫", "∮"]);

const escape = (text: string) =>
  text
    .replace(/&/gu, "&amp;")
    .replace(/</gu, "&lt;")
    .replace(/>/gu, "&gt;")
    .replace(/"/gu, "&quot;");

type Token = { kind: "command"; name: string } | { kind: "char"; value: string };

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  for (let at = 0; at < source.length;) {
    const char = source[at]!;
    if (char === "\\") {
      const word = /^\\([A-Za-z]+|.)/u.exec(source.slice(at));
      const name = word?.[1] ?? "\\";
      tokens.push({ kind: "command", name });
      at += 1 + name.length;
    } else if (/\s/u.test(char)) {
      at += 1;
    } else {
      tokens.push({ kind: "char", value: char });
      at += 1;
    }
  }
  return tokens;
}

class Reader {
  at = 0;
  constructor(private readonly tokens: Token[]) {}
  peek(): Token | undefined {
    return this.tokens[this.at];
  }
  next(): Token | undefined {
    return this.tokens[this.at++];
  }
}

/** One argument: a `{...}` group or a single token. */
function argument(reader: Reader, depth: number): string {
  const token = reader.peek();
  if (token?.kind === "char" && token.value === "{") {
    reader.next();
    return row(sequence(reader, depth + 1, "}"));
  }
  const one = atom(reader, depth + 1);
  return one ?? "<mrow></mrow>";
}

/** Raw text up to the closing brace, for `\text{...}`. */
function rawGroup(reader: Reader): string {
  const token = reader.peek();
  if (!(token?.kind === "char" && token.value === "{")) return "";
  reader.next();
  let text = "";
  let open = 1;
  for (let token = reader.next(); token; token = reader.next()) {
    if (token.kind === "char" && token.value === "{") open += 1;
    if (token.kind === "char" && token.value === "}") {
      open -= 1;
      if (open === 0) break;
    }
    text += token.kind === "char" ? token.value : ` ${token.name}`;
  }
  return text;
}

const row = (parts: string[]) =>
  parts.length === 1 ? parts[0]! : `<mrow>${parts.join("")}</mrow>`;

function atom(reader: Reader, depth: number): string | null {
  const token = reader.next();
  if (!token) return null;
  if (depth > MAX_DEPTH)
    return `<mi>${escape(token.kind === "char" ? token.value : token.name)}</mi>`;
  if (token.kind === "char") {
    const value = token.value;
    if (value === "{") return row(sequence(reader, depth + 1, "}"));
    if (/[0-9.]/u.test(value)) {
      let number = value;
      while (
        reader.peek()?.kind === "char" &&
        /[0-9.]/u.test((reader.peek() as { value: string }).value)
      ) {
        number += (reader.next() as { value: string }).value;
      }
      return `<mn>${escape(number)}</mn>`;
    }
    if (/\p{L}/u.test(value)) return `<mi>${escape(value)}</mi>`;
    return `<mo>${escape(value)}</mo>`;
  }
  const name = token.name;
  if (name === "frac" || name === "dfrac" || name === "tfrac") {
    const top = argument(reader, depth);
    const bottom = argument(reader, depth);
    return `<mfrac>${top}${bottom}</mfrac>`;
  }
  if (name === "sqrt") {
    const next = reader.peek();
    if (next?.kind === "char" && next.value === "[") {
      reader.next();
      const index = row(sequence(reader, depth + 1, "]"));
      return `<mroot>${argument(reader, depth)}${index}</mroot>`;
    }
    return `<msqrt>${argument(reader, depth)}</msqrt>`;
  }
  if (name === "text" || name === "mathrm" || name === "textrm") {
    return `<mtext>${escape(rawGroup(reader))}</mtext>`;
  }
  if (name === "left" || name === "right") {
    const fence = reader.next();
    const value =
      fence?.kind === "char" ? fence.value : fence ? (OPERATORS[fence.name] ?? fence.name) : "";
    return value === "." || !value ? "" : `<mo stretchy="true">${escape(value)}</mo>`;
  }
  if (name === "," || name === ";" || name === "quad" || name === "qquad" || name === " ") {
    return `<mspace width="${name === "qquad" ? "2em" : name === "quad" ? "1em" : "0.3em"}"></mspace>`;
  }
  if (
    name === "{" ||
    name === "}" ||
    name === "%" ||
    name === "$" ||
    name === "#" ||
    name === "&" ||
    name === "_"
  ) {
    return `<mo>${escape(name)}</mo>`;
  }
  if (name === "\\") return "";
  if (GREEK[name]) return `<mi>${GREEK[name]}</mi>`;
  if (WORDS.has(name)) return `<mi>${name}</mi>`;
  if (OPERATORS[name]) {
    const symbol = OPERATORS[name];
    return LARGE.has(symbol) ? `<mo largeop="true">${symbol}</mo>` : `<mo>${symbol}</mo>`;
  }
  return `<mi>${escape(`\\${name}`)}</mi>`;
}

/** Atoms with their scripts, until `close` or the end. */
function sequence(reader: Reader, depth: number, close?: string): string[] {
  const parts: string[] = [];
  for (;;) {
    const token = reader.peek();
    if (!token) break;
    if (close && token.kind === "char" && token.value === close) {
      reader.next();
      break;
    }
    if (token.kind === "char" && (token.value === "^" || token.value === "_")) {
      reader.next();
      const base = parts.pop() ?? "<mrow></mrow>";
      const script = argument(reader, depth);
      const after = reader.peek();
      const other = token.value === "^" ? "_" : "^";
      if (after?.kind === "char" && after.value === other) {
        reader.next();
        const second = argument(reader, depth);
        const [sub, sup] = token.value === "_" ? [script, second] : [second, script];
        parts.push(`<msubsup>${base}${sub}${sup}</msubsup>`);
      } else {
        parts.push(
          token.value === "^" ? `<msup>${base}${script}</msup>` : `<msub>${base}${script}</msub>`,
        );
      }
      continue;
    }
    const next = atom(reader, depth);
    if (next) parts.push(next);
  }
  return parts;
}

/** MathML for one TeX formula; `display` draws it as a block. */
export function texToMathML(source: string, display = false): string {
  const tex = source.trim();
  if (!tex || tex.length > MAX_TEX) return escape(display ? `$$${source}$$` : `$${source}$`);
  const parts = sequence(new Reader(tokenize(tex)), 0);
  const body = parts.join("");
  const annotation = `<annotation encoding="application/x-tex">${escape(tex)}</annotation>`;
  return `<math xmlns="http://www.w3.org/1998/Math/MathML"${display ? ' display="block"' : ""}><semantics><mrow>${body}</mrow>${annotation}</semantics></math>`;
}
