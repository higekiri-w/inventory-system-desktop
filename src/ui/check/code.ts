// 画面の code を構文の木で読み、欄とボタンを書いた所と、覚える変数を集める。parts.mjs（照らす）と build.mjs（印を付ける）が使う。
// ponytail: 書き替えは、名から直に続く所だけを見る。別の const に取ってから書き替える形が出たら広げる
import fs from "node:fs";
import path from "node:path";
import ts from "typescript";

/** 大文字は、渡した物をそのまま input に付ける部品 */
const PART = /^(input|textarea|select|button|Field|SearchBox|Typed)$/;
const PUT = /^(set|add|push|pop|shift|unshift|splice|sort|reverse|fill|delete|clear)$/;
const { PlusPlusToken, MinusMinusToken, FirstAssignment, LastAssignment } = ts.SyntaxKind;
const each = (n: ts.Node, see: (n: ts.Node) => void) => {
  see(n);
  ts.forEachChild(n, (x) => {
    each(x, see);
  });
};

/** 欄とボタンを書いた所の名と、印を差し込む位置 */
export function sites(file: string, text: string) {
  const src = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const all: { at: string; end: number }[] = [];
  each(src, (n) => {
    if (!ts.isJsxOpeningElement(n) && !ts.isJsxSelfClosingElement(n)) return;
    const tag = n.tagName.getText();
    const { line, character } = src.getLineAndCharacterOfPosition(n.getStart());
    const at = `${path.basename(file)}:${line + 1}:${character + 1} の ${tag}`;
    if (PART.test(tag)) all.push({ at, end: n.tagName.end });
  });
  return all;
}

/** 書き替える式の、相手 */
function target(n: ts.Node): ts.Node | undefined {
  if (ts.isBinaryExpression(n)) {
    const op = n.operatorToken.kind;
    return op >= FirstAssignment && op <= LastAssignment ? n.left : undefined;
  }
  if (ts.isPrefixUnaryExpression(n) || ts.isPostfixUnaryExpression(n))
    return n.operator === PlusPlusToken || n.operator === MinusMinusToken ? n.operand : undefined;
  if (ts.isDeleteExpression(n)) return n.expression;
  if (ts.isCallExpression(n) && ts.isPropertyAccessExpression(n.expression)) {
    if (n.expression.getText() === "Object.assign") return n.arguments[0];
    return PUT.test(n.expression.name.text) ? n.expression.expression : undefined;
  }
}
/** 全部の画面の code から、書いた所、act の名、覚える変数（一番外の let、中身を書き替える const、state.ts の項目）を集める */
export function read(ui: string) {
  const files = fs
    .readdirSync(ui, { recursive: true, encoding: "utf8" })
    .filter((f) => /\.tsx?$/.test(f) && !/^(data|check)[\\/]/.test(f))
    .map((f) => path.join(ui, f));
  const program = ts.createProgram(files, { noLib: true, noResolve: true, types: [] });
  const checker = program.getTypeChecker();
  const put = new Set<ts.Symbol | undefined>();
  const [parts, acts, kept] = [[] as string[], [] as string[], [] as string[]];
  const all = files.flatMap((f) => program.getSourceFile(f) ?? []);
  for (const src of all) {
    parts.push(...sites(src.fileName, src.text).map((x) => x.at));
    each(src, (n) => {
      if (ts.isJsxAttribute(n) && n.name.getText(src) === "act" && n.initializer)
        each(n.initializer, (s) => ts.isStringLiteralLike(s) && acts.push(s.text));
      let x = target(n);
      while (x && (ts.isPropertyAccessExpression(x) || ts.isElementAccessExpression(x)))
        x = x.expression;
      const s = x && checker.getSymbolAtLocation(x);
      put.add(s && s.flags & ts.SymbolFlags.Alias ? checker.getAliasedSymbol(s) : s);
    });
  }
  for (const src of all) {
    const file = path.basename(src.fileName).replace(/\.tsx?$/, "");
    const names = (n: ts.BindingName, always: boolean): void => {
      if (!ts.isIdentifier(n)) {
        for (const e of n.elements) if (ts.isBindingElement(e)) names(e.name, always);
      } else if (always || put.has(checker.getSymbolAtLocation(n))) kept.push(`${file} ${n.text}`);
    };
    for (const n of src.statements) {
      if (file === "state" && ts.isInterfaceDeclaration(n) && n.name.text === "State")
        kept.push(...n.members.map((m) => `S.${m.name?.getText(src) ?? ""}`));
      if (ts.isVariableStatement(n))
        for (const d of n.declarationList.declarations)
          if (d.name.getText(src) !== "S")
            names(d.name, !(n.declarationList.flags & ts.NodeFlags.Const));
    }
  }
  return { parts, acts, kept };
}
