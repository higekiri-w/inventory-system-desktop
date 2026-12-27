// 外側の配置（下絵 46）: grid の子に行と列が全部書いてあり、在るはずのます目に入ること。書き忘れると、窓の外へ回っても字の検査では分からない
import { createRequire } from "node:module";
import fs from "node:fs";
import assert from "node:assert";
import "./assert.mjs";
const { Window } = await import(
  createRequire(process.cwd() + "/package.json")
    .resolve("happy-dom")
    .replace(/\.cjs$/, ".js")
);
const html = fs.readFileSync(process.argv[2], "utf8"),
  m = html.match(/<script>([\s\S]*)<\/script>/);
const w = new Window({ width: 1366, height: 700, url: "http://localhost/" });
w.document.write(html.replace(m[0], ""));
new Function("window", "document", m[1])(w, w.document);
const d = w.document;
const line = (v, n) =>
  v === undefined || v === "" || v === "auto" ? NaN : +v < 0 ? n + 2 + +v : +v;
function cell(e, cols, rows) {
  const s = w.getComputedStyle(e),
    at = e.id || e.className || e.tagName,
    ax = (a, n) => {
      const [x, y] = String(s[a] || "")
          .split("/")
          .map((t) => t.trim()),
        p = line(x || s[a + "Start"], n),
        q = y ? line(y, n) : line(s[a + "End"], n);
      assert.ok(p >= 1, `${at}: ${a} が書いていない`);
      const z = q || p + 1;
      assert.ok(z <= n + 1, `${at}: ${a} が枠の外 ${p}/${z}`);
      return `${p}/${z}`;
    };
  return ax("gridRow", rows) + " " + ax("gridColumn", cols);
}
const eq = (e, c, r, v) => assert.equal(cell(e, c, r), v, e.id || e.tagName);
eq(d.getElementById("bar"), 2, 2, "1/2 1/3");
eq(d.querySelector("nav"), 2, 2, "1/3 1/2");
const grip = d.getElementById("grip");
assert.ok(grip, "右の枠の境目が無い");
let n = 0;
for (const main of d.querySelectorAll("main")) {
  // 開いている途中と、開けないときは、メニューと上の帯の場所も使う
  eq(main, 2, 2, main.id === "boot" ? "1/3 1/3" : "2/3 2/3");
  const sales = main.id === "sales",
    one = main.classList.contains("one"),
    rows = sales ? 3 : 2,
    cols = one ? 1 : 2,
    o = sales ? 1 : 0;
  main.append(grip);
  for (const e of main.children) {
    if (e.tagName === "DIALOG") continue; // 開いた窓は、ます目の外に出る
    if (e !== grip) n++;
    // 1 列の画面の面（まとめて登録の結果）は、一覧と同じ場所に出る
    if (e.classList.contains("left") || (one && e.classList.contains("pane")))
      eq(e, cols, rows, `${1 + o}/${2 + o} 1/2`);
    else if (e.classList.contains("pane") || (e.id === "grip" && !one))
      eq(e, cols, rows, `${1 + o}/${rows + 1} 2/3`);
    else if (e.tagName === "FOOTER")
      assert.match(cell(e, cols, rows), new RegExp(`^${rows}/${rows + 1} 1/`));
    else if (e.id === "steps") eq(e, cols, rows, "1/2 1/3");
    else if (e.id === "desk") eq(e, cols, rows, "2/3 1/3");
    else if (e.id !== "grip") assert.fail("知らない子 " + (e.id || e.tagName));
  }
}
assert.ok(n, "見る要素が 1 つも無い");
// 画面の中で使う class が、fit() が body に付ける float・shut と同じ名だと、全体の幅と余白が変わる
const body = () => {
  const { width, maxWidth, margin } = w.getComputedStyle(d.body);
  return [width, maxWidth, margin].join();
};
const open = body();
w.happyDOM.setViewport({ width: 1000 });
w.dispatchEvent(new w.Event("resize"));
assert.ok(d.body.matches(".float.shut"));
assert.equal(body(), open, "メニューを畳むと、画面の全体の幅か余白が変わる");
// 窓を広げて列が消えることが無い。文字 3 段と枠 280〜480 の全部で、画面が決めた枠の幅から一覧の幅を出し、列を隠す境をまたいで縮まないかを見る
// 境の上でも狭まるのは、もともと広いときだけ出す 2 つ（.wide と .opt3）だけ
const css = html.split("</style>")[0];
const at = [...css.matchAll(/@container list \((?:min|max)-width: ([\d.]+)px\) \{([^@]*?\})\s*\}/g)]
  .filter(([, , body]) => /display: none/.test(body) && !body.includes(".opt3 {"))
  .map(([, px]) => Number(px));
assert.ok(at.length >= 2, `隠す決まりが ${at.length} つしか読めない`);
for (const [size, zoom] of [
  ["m", 1],
  ["l", 1],
  ["s", 0.9],
]) {
  d.body.dataset.size = size;
  let was = [];
  for (let width = 960; width <= 2400; width++) {
    w.happyDOM.setViewport({ width });
    w.dispatchEvent(new w.Event("resize"));
    const max = Number(grip.getAttribute("aria-valuemax"));
    const menu = d.body.matches(".float, .shut") ? 0 : 196;
    const now = [];
    for (let want = 280; want <= 480; want++) now.push(width / zoom - menu - Math.min(want, max));
    for (const [k, list] of now.entries()) {
      assert.ok(list >= 640, `窓 ${width}、文字 ${size}: 一覧が ${list} になる`);
      const gone = at.find((px) => was[k] > px && list <= px);
      assert.ok(
        !gone,
        `窓を ${width} に広げると、枠 ${280 + k}・文字 ${size} で一覧が ${list} になり、列が消える`,
      );
    }
    was = now;
  }
}
console.log("OK", n);
process.exit(0);
