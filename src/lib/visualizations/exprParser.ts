import { MAX_EXPRESSION_LENGTH } from "./types.ts";

type Token =
  | { readonly type: "num"; readonly value: number }
  | { readonly type: "ident"; readonly name: string }
  | { readonly type: "op"; readonly op: "+" | "-" | "*" | "/" | "^" }
  | { readonly type: "lparen" }
  | { readonly type: "rparen" }
  | { readonly type: "comma" };

const CONSTANTS: Readonly<Record<string, number>> = {
  pi: Math.PI,
  e: Math.E,
  tau: Math.PI * 2,
};

const FUNCTIONS: Readonly<Record<string, (...args: number[]) => number>> = {
  sin: (x) => Math.sin(x),
  cos: (x) => Math.cos(x),
  tan: (x) => {
    const c = Math.cos(x);
    if (Math.abs(c) < 1e-12) return Number.NaN;
    return Math.tan(x);
  },
  asin: (x) => Math.asin(x),
  acos: (x) => Math.acos(x),
  atan: (x) => Math.atan(x),
  sinh: (x) => Math.sinh(x),
  cosh: (x) => Math.cosh(x),
  tanh: (x) => Math.tanh(x),
  exp: (x) => Math.exp(x),
  ln: (x) => (x <= 0 ? Number.NaN : Math.log(x)),
  log10: (x) => (x <= 0 ? Number.NaN : Math.log10(x)),
  sqrt: (x) => (x < 0 ? Number.NaN : Math.sqrt(x)),
  abs: (x) => Math.abs(x),
  floor: (x) => Math.floor(x),
  ceil: (x) => Math.ceil(x),
  min: (...args) => Math.min(...args),
  max: (...args) => Math.max(...args),
  clamp: (x, lo, hi) => Math.min(hi, Math.max(lo, x)),
  sigmoid: (x) => 1 / (1 + Math.exp(-x)),
  relu: (x) => Math.max(0, x),
};

const FUNCTION_ARITY: Readonly<Record<string, number | "var">> = {
  sin: 1,
  cos: 1,
  tan: 1,
  asin: 1,
  acos: 1,
  atan: 1,
  sinh: 1,
  cosh: 1,
  tanh: 1,
  exp: 1,
  ln: 1,
  log10: 1,
  sqrt: 1,
  abs: 1,
  floor: 1,
  ceil: 1,
  min: "var",
  max: "var",
  clamp: 3,
  sigmoid: 1,
  relu: 1,
};

export type ExprAst =
  | { readonly type: "lit"; readonly value: number }
  | { readonly type: "var"; readonly name: string }
  | { readonly type: "neg"; readonly child: ExprAst }
  | {
      readonly type: "bin";
      readonly op: "+" | "-" | "*" | "/" | "^";
      readonly left: ExprAst;
      readonly right: ExprAst;
    }
  | {
      readonly type: "call";
      readonly name: string;
      readonly args: readonly ExprAst[];
    };

function tokenize(raw: string): readonly Token[] {
  if (raw.length === 0 || raw.length > MAX_EXPRESSION_LENGTH) {
    throw new Error(
      `Expression length must be 1..${MAX_EXPRESSION_LENGTH} chars`,
    );
  }
  const tokens: Token[] = [];
  let i = 0;
  while (i < raw.length) {
    const ch = raw[i]!;
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (/[0-9.]/.test(ch)) {
      let end = i;
      while (end < raw.length && /[0-9.eE+-]/.test(raw[end]!)) {
        const cur = raw[end]!;
        if (
          (cur === "+" || cur === "-") &&
          raw[end - 1]?.toLowerCase() !== "e"
        ) {
          break;
        }
        end += 1;
      }
      const numStr = raw.slice(i, end);
      const val = Number(numStr);
      if (!Number.isFinite(val)) {
        throw new Error(`Invalid numeric literal '${numStr}'`);
      }
      tokens.push({ type: "num", value: val });
      i = end;
      continue;
    }
    if (/[a-zA-Z_]/.test(ch)) {
      let end = i;
      while (end < raw.length && /[a-zA-Z0-9_]/.test(raw[end]!)) {
        end += 1;
      }
      tokens.push({ type: "ident", name: raw.slice(i, end) });
      i = end;
      continue;
    }
    if (ch === "+" || ch === "-" || ch === "*" || ch === "/" || ch === "^") {
      tokens.push({ type: "op", op: ch });
      i += 1;
      continue;
    }
    if (ch === "(") {
      tokens.push({ type: "lparen" });
      i += 1;
      continue;
    }
    if (ch === ")") {
      tokens.push({ type: "rparen" });
      i += 1;
      continue;
    }
    if (ch === ",") {
      tokens.push({ type: "comma" });
      i += 1;
      continue;
    }
    throw new Error(`Unsupported character '${ch}' in mathematical expression`);
  }
  return tokens;
}

const ALLOWED_VARIABLES = new Set(["x", "t", "a", "b", "c"]);

export function compileSafeMathExpression(raw: string): ExprAst {
  const tokens = tokenize(raw.trim());
  let pos = 0;
  let nodeCount = 0;

  const guardNode = <T extends ExprAst>(node: T): T => {
    nodeCount += 1;
    if (nodeCount > 128) {
      throw new Error("Expression complexity exceeds safety bound (128 nodes)");
    }
    return node;
  };

  const peek = () => tokens[pos];
  const consume = () => tokens[pos++];

  function parsePrimary(depth: number): ExprAst {
    if (depth > 24) throw new Error("Expression nesting exceeds limit");
    const tok = peek();
    if (!tok) throw new Error("Unexpected end of expression");

    if (tok.type === "num") {
      consume();
      return guardNode({ type: "lit", value: tok.value });
    }
    if (tok.type === "lparen") {
      consume();
      const inner = parseAddSub(depth + 1);
      if (peek()?.type !== "rparen") {
        throw new Error("Missing closing parenthesis ')'");
      }
      consume();
      return inner;
    }
    if (tok.type === "ident") {
      consume();
      const lower = tok.name.toLowerCase();
      if (peek()?.type === "lparen") {
        const fnArity = FUNCTION_ARITY[lower];
        if (!fnArity) {
          throw new Error(`Unknown or disallowed math function '${tok.name}'`);
        }
        consume();
        const args: ExprAst[] = [];
        if (peek()?.type !== "rparen") {
          while (true) {
            args.push(parseAddSub(depth + 1));
            if (peek()?.type === "comma") {
              consume();
              continue;
            }
            break;
          }
        }
        if (peek()?.type !== "rparen") {
          throw new Error(`Expected ')' after arguments to ${tok.name}`);
        }
        consume();
        if (fnArity === "var") {
          if (args.length === 0)
            throw new Error(`${tok.name}() requires >= 1 argument`);
        } else if (args.length !== fnArity) {
          throw new Error(
            `${tok.name}() expects ${fnArity} argument(s), got ${args.length}`,
          );
        }
        return guardNode({ type: "call", name: lower, args });
      }
      if (CONSTANTS[lower] !== undefined) {
        return guardNode({ type: "lit", value: CONSTANTS[lower]! });
      }
      if (ALLOWED_VARIABLES.has(lower)) {
        return guardNode({ type: "var", name: lower });
      }
      throw new Error(
        `Unknown identifier '${tok.name}' (allowed variables: x, t, a, b, c)`,
      );
    }
    throw new Error(`Unexpected token in expression`);
  }

  function parseUnary(depth: number): ExprAst {
    const tok = peek();
    if (tok?.type === "op" && tok.op === "-") {
      consume();
      return guardNode({ type: "neg", child: parseUnary(depth + 1) });
    }
    if (tok?.type === "op" && tok.op === "+") {
      consume();
      return parseUnary(depth + 1);
    }
    return parsePrimary(depth);
  }

  function parsePower(depth: number): ExprAst {
    const left = parseUnary(depth);
    const tok = peek();
    if (tok?.type === "op" && tok.op === "^") {
      consume();
      const right = parsePower(depth + 1);
      return guardNode({ type: "bin", op: "^", left, right });
    }
    return left;
  }

  function parseMulDiv(depth: number): ExprAst {
    let left = parsePower(depth);
    while (peek()?.type === "op") {
      const tok = peek();
      if (tok?.type !== "op" || (tok.op !== "*" && tok.op !== "/")) break;
      consume();
      const right = parsePower(depth + 1);
      left = guardNode({ type: "bin", op: tok.op, left, right });
    }
    return left;
  }

  function parseAddSub(depth: number): ExprAst {
    let left = parseMulDiv(depth);
    while (peek()?.type === "op") {
      const tok = peek();
      if (tok?.type !== "op" || (tok.op !== "+" && tok.op !== "-")) break;
      consume();
      const right = parseMulDiv(depth + 1);
      left = guardNode({ type: "bin", op: tok.op, left, right });
    }
    return left;
  }

  const ast = parseAddSub(0);
  if (pos !== tokens.length) {
    throw new Error("Unexpected trailing tokens in expression");
  }
  return ast;
}

export function evaluateMathAst(
  ast: ExprAst,
  vars: Readonly<Record<string, number>>,
): number | null {
  let raw: number;
  switch (ast.type) {
    case "lit":
      raw = ast.value;
      break;
    case "var":
      raw = vars[ast.name] ?? Number.NaN;
      break;
    case "neg": {
      const v = evaluateMathAst(ast.child, vars);
      raw = v === null ? Number.NaN : -v;
      break;
    }
    case "bin": {
      const l = evaluateMathAst(ast.left, vars);
      const r = evaluateMathAst(ast.right, vars);
      if (l === null || r === null) return null;
      switch (ast.op) {
        case "+":
          raw = l + r;
          break;
        case "-":
          raw = l - r;
          break;
        case "*":
          raw = l * r;
          break;
        case "/":
          if (Math.abs(r) < 1e-12) return null;
          raw = l / r;
          break;
        case "^":
          raw = Math.pow(l, r);
          break;
      }
      break;
    }
    case "call": {
      const fn = FUNCTIONS[ast.name];
      if (!fn) return null;
      const evaluated = ast.args.map((a) => evaluateMathAst(a, vars));
      if (evaluated.some((v) => v === null)) return null;
      raw = fn(...(evaluated as number[]));
      break;
    }
  }
  if (!Number.isFinite(raw) || Math.abs(raw) > 1e9) {
    return null;
  }
  return raw;
}
