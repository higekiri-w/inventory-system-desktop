// 別の組が持つ欄へ、値を入れる・中身を作り直す所を挙げる。同じ欄を 2 者が書くと、JSX に替えたときに壊れる。
// ponytail: $("id") に直に続く書込みだけを見る。変数に取ってから書く形が出たら広げる
import fs from "node:fs";
import path from "node:path";
import ts from "typescript";

const TEAM = Object.entries({
  box: ["boxes", "box", "dlg"],
  goods: ["goods"],
  take: ["take", "sheet"],
  bulk: ["bulk", "file"],
  regist: ["regist", "vendor"],
  sales: ["sales"],
  reprice: ["reprice", "pickdlg", "hist", "link"],
  config: ["config", "backup"],
  shell: ["shell", "home", "boot"],
}).flatMap(([team, all]) => all.map((x): [string, string] => [x, team]));
const teams = new Map(TEAM);
const team = (x: string) => teams.get(x) ?? x;
const SET = /^(innerHTML|outerHTML|textContent|hidden|value|checked|disabled|className|inert)$/;
const CALL =
  /^(setAttribute|removeAttribute|toggleAttribute|insertAdjacent\w+|remove|append|prepend|replace\w+|(add|remove|toggle) of classList)$/;

/** id を変数で持つ所。どれも自分の組の欄だけだと読んで確かめた（shell は、画面の出し入れ） */
const SEEN = new Set([
  "legacy/goods.ts id.innerHTML",
  "legacy/goods.ts id.toggle of classList",
  "legacy/goods.ts id.value",
  "legacy/goods.ts x.value",
  "legacy/regist.ts id.value",
  "legacy/sales.ts id.setAttribute",
  "legacy/shell.ts id.hidden",
]);

export function cross(ui: string) {
  const own = new Map<string, string>();
  let cur = "shell";
  const html = fs
    .readFileSync(path.join(ui, "check/mock/nimotsu-45.html"), "utf8")
    .split("<script>")[0];
  for (const [all, screen, id] of html.matchAll(
    /<(?:main|dialog) id="(\w+)"|<\/(?:main|dialog)>|id="(\w+)"/g,
  )) {
    if (all[1] === "/") cur = "shell";
    else {
      cur = screen || cur;
      own.set(screen || id, team(cur));
    }
  }
  const files = ["", "legacy", "screens"]
    .flatMap((d) =>
      fs.existsSync(path.join(ui, d))
        ? fs.readdirSync(path.join(ui, d)).map((f) => path.posix.join(d, f))
        : [],
    )
    .filter((f) => /^(legacy\/.*\.ts|(?!Frame|parts).*\.tsx)$/.test(f));
  const found = new Set<string>();
  for (const f of files) {
    const text = fs.readFileSync(path.join(ui, f), "utf8");
    const me = team(path.basename(f).split(".")[0]);
    const mine = new Set(
      [...text.matchAll(/ id="(\w+)"/g)].map((m) => m[1]).filter((x) => !own.has(x)),
    );
    const visit = (n: ts.Node) => {
      if (ts.isCallExpression(n) && n.expression.getText() === "$" && n.arguments.length) {
        const [a] = n.arguments;
        const id = ts.isStringLiteral(a) ? a.text : null;
        let c: ts.Node = n;
        let p: ts.Node = n.parent;
        if (ts.isNonNullExpression(p)) [c, p] = [p, p.parent];
        let name = ts.isPropertyAccessExpression(p) ? p.name.text : "";
        [c, p] = [p, p.parent];
        if (name === "classList" && ts.isPropertyAccessExpression(p)) {
          name = `${p.name.text} of classList`;
          [c, p] = [p, p.parent];
        }
        const op = ts.isBinaryExpression(p) && p.left === c ? p.operatorToken.kind : 0;
        const step =
          ts.isPostfixUnaryExpression(p) ||
          (ts.isPrefixUnaryExpression(p) && p.operator !== ts.SyntaxKind.ExclamationToken);
        const set =
          step || (op >= ts.SyntaxKind.FirstAssignment && op <= ts.SyntaxKind.LastAssignment);
        const writes = set ? SET.test(name) : ts.isCallExpression(p) && CALL.test(name);
        if (writes && !(id && ((own.get(id) ?? "shell") === me || mine.has(id))))
          found.add(`${f} ${id ?? a.getText()}.${name}`);
      }
      ts.forEachChild(n, visit);
    };
    visit(ts.createSourceFile(f, text, ts.ScriptTarget.Latest, true));
  }
  return [...found].filter((x) => !SEEN.has(x)).sort();
}
