import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { beforeAll, describe, expect, it } from "vitest";
import { build, compare } from "./compare";
import { cross } from "./cross";
import { face } from "./fonts";

const here = import.meta.dirname;
const root = path.join(here, "../../..");
const mock = path.join(here, "mock/nimotsu-46.html");
const checks = fs.readdirSync(path.join(here, "mock/checks")).sort();
const seeds = Array.from({ length: 28 }, (_, k) => k); // 左の目次の 12 項目に 2 通りずつと、目次に無い 4 画面
const run = promisify(execFile);
let tmp = "";
let app = "";

async function same(script: string, seed = 0) {
  expect(await compare(tmp, script, app, seed)).toBe("");
}

beforeAll(async () => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), "port-"));
  app = path.join(tmp, "app.html");
  await build(app);
  return () => {
    fs.rmSync(tmp, { recursive: true });
  };
});

/** confirm.mjs の場面の順 */
const windows = [
  "戻る・Esc・二度押し・題の焦点、ボタンの一覧",
  "仕入れの 2 つの問いと、取り消し",
  "仕入れの中で変えた売価",
  "値札を替えた後の売価",
  "一括変更の境と、保存の失敗",
  "売価が空の商品",
  "まとめて登録の 40 商品と CSV",
  "値札・レジ・在庫なしと、窓を出さない保存",
].map((name, scene): [string, number] => [name, scene]);

/** after.mjs の場面の順 */
const after = [
  "二度押し",
  "まとめて登録",
  "全部の値札",
  "在庫なし",
  "レジ",
  "仕入れへ戻る",
  "仕入れの数・番号・原価・日・取り消し",
].map((name, scene): [string, number] => [name, scene]);

/** shell.mjs の場面の順 */
const shells = [
  "窓の幅の境とメニュー",
  "右の枠の幅",
  "足すボタンと保存の失敗",
  "確認の窓とメニューと開けない画面",
  "今日へ戻る",
  "売上の一覧と右の枠",
].map((name, scene): [string, number] => [name, scene]);

describe("下絵 46 と同じに動く", () => {
  it("検査は 20 本ある", () => {
    expect(checks).toHaveLength(20);
  });
  it.concurrent.each(checks)("検査 20 本を流し、操作のたびに同じ: %s", async (f) => {
    await same(path.join(here, "mock/checks", f));
  });
  it.concurrent("20 本と乱数が通らない操作のたびに同じ", async () => {
    await same(path.join(here, "steps.mjs"));
  });
  it.concurrent.each(windows)("確認の窓（D-207）、操作のたびに同じ: %s", async (_, scene) => {
    await same(path.join(here, "confirm.mjs"), scene);
  });
  it.concurrent.each(after)("決めた後（D-215）、操作のたびに同じ: %s", async (_, scene) => {
    await same(path.join(here, "after.mjs"), scene);
  });
  it.concurrent.each(shells)("外側の形（D-208）、操作のたびに同じ: %s", async (_, scene) => {
    await same(path.join(here, "shell.mjs"), scene);
  });
  it.concurrent.each(seeds)("乱数の操作のたびに同じ: 種 %i", async (seed) => {
    await same(path.join(here, "walk.mjs"), seed);
  });
});

it("右の枠の幅を、開き直しても覚える（D-208）", async () => {
  await run("node", [path.join(here, "pane.mjs"), app], { cwd: root });
});

it("外側のます目に、行と列が全部書いてある", async () => {
  await run("node", [path.join(here, "cells.mjs"), app], { cwd: root });
});

it("打つ数と、表の額・数・決まった言葉が、欄と列に入る（D-208）", async () => {
  await run("node", [path.join(here, "widths.mjs"), app], { cwd: root });
});

it("刷る紙 4 つの書体は、番号も名も額も、前のまま（D-220）", async () => {
  await run("node", [path.join(here, "paper.mjs"), app], { cwd: root });
});

it("CSS は、足した所を除いて下絵のまま", () => {
  // 置いてある next.css でなく、入口から実際に取り込まれたものを見る。足した所も、書いてあるとおりの文だけを許す
  const page = fs.readFileSync(app, "utf8").split("<script>")[0];
  const css = (html: string) => /<style>([\s\S]*)<\/style>/.exec(html)?.[1];
  const mine = `  /* ここから下だけが、下絵に足したもの */
  #root { display: contents; }
  /* 「開いています」は太い字だけなので、ふつうの字の書体もここで読み始め、最初の画面の字を待たせない（D-251） */
  #bootbox::before { content: "円"; position: absolute; visibility: hidden; }
  /* まだつないでいない画面と、開けない画面 */
  .shutpage { width: 560px; max-width: 90%; margin: 72px auto; } .shutpage h2 { font-size: 28px; margin-bottom: 10px; }
  /* バックアップ。戻す間は、右の面を薄くしない */
  main[inert]:has(.busy) { opacity: 1; }
  /* 時刻が読めないときの長い言葉は、狭い枠で「とりません」が切れないように縮める */
  #utime:has([value=""]) { font-size: min(20px, 6cqi); }
  /* 右の面の題は、狭い枠でも 1 行に入るように縮め、文は言葉の途中で折らない */
  #upane :is(h2, strong) { font-size: min(24px, 9.9cqi); } #upane :is(h2, strong, p) { word-break: auto-phrase; }
  /* 消えた商品の名と番号の間は、いつも空ける。入らなければ、番号を次の行の右へ送る */
  #upane .slim div { flex-wrap: wrap; column-gap: 12px; } #upane .slim dd { margin-left: auto; }
  #udlg, #bdlg { width: 560px; max-width: 90vw; padding: 26px 28px; border: 2px solid var(--ink); border-radius: 6px; font: inherit; color: inherit; } #udlg::backdrop, #bdlg::backdrop { background: #0006; } #udlg h2, #bdlg h2 { font-size: 24px; margin-bottom: 8px; } #udlg .go, #bdlg .go { margin-top: 20px; } #bdlg .link { margin-left: 20px; font-size: 18px; }
`;
  // 書体の番地だけは、置いてある所からの道が違う。書き替えるのはアプリの側だけで、下絵は書いてあるまま比べる
  const drawn = String(css(fs.readFileSync(mock, "utf8").split("<script>")[0]));
  expect(String(css(page)).replaceAll("url(fonts/", "url(../../fonts/")).toBe(`${drawn}${mine}`);
  expect(page.match(/<style|<link/g)).toHaveLength(1);
  const look = String(css(page));
  // 画面の書体は 1 つ。番号だけの書体は、紙に 1 か所だけ在る。下線で押せることを示さない（D-220）
  expect(look).not.toContain("underline");
  expect(look.match(/.*UDGothic.*/g)).toEqual([
    '  :is(#paper, #ppaper) .jan { font-family: "BIZ UDGothic", "BIZ UDゴシック", monospace; }',
  ]);
  // 消す・やめるは、赤い字と薄い赤の枠
  expect(look).toContain("\n  .drop:not(#_) { color: #b3261e; border-color: #d9a39e; }");
  // ふつうの字は太さ 500 の file、太字は 700 の file（D-251）。build.mjs は書体の番地を書き替えて戻すので、組み立てる前の字も見る
  for (const text of [look, fs.readFileSync(path.join(root, "src/ui/next.css"), "utf8")])
    expect(text.match(/@font-face \{.*\}/g)).toEqual([
      '@font-face { font-family: "Bundled Noto Sans JP"; font-weight: 400; src: url(fonts/NotoSansJP-Medium.woff) format("woff"); font-display: block; }',
      '@font-face { font-family: "Bundled Noto Sans JP"; font-weight: 700; src: url(fonts/NotoSansJP-Bold.woff) format("woff"); font-display: block; }',
    ]);
  expect(["Medium", "Bold"].map((x) => face(`NotoSansJP-${x}.woff`).weight)).toEqual([500, 700]);
  // 画面は同梱の書体、読めなければ BIZ UDPゴシック。紙は、枚数を変えないように、前からの BIZ UDPゴシック
  const biz = '"BIZ UDPGothic", "BIZ UDPゴシック",';
  expect(look).toContain(`\n    font: 18px/1.5 "Bundled Noto Sans JP", ${biz} sans-serif;\n`);
  expect(look).toContain(
    `\n  :is(#paper, #ppaper) { font-family: ${biz} "Noto Sans JP", sans-serif; width: 210mm;`,
  );
  expect(look.match(/font-family:|font: [^i]/g)).toHaveLength(5);
  // 字の大きさは 16・18・20・24 だけ。ほかは、画面いっぱいの面の題・窓の合計・数を打つ欄と、大きく見せる額
  const px = (text: string, re: RegExp) => new Set([...text.matchAll(re)].map((m) => Number(m[1])));
  const sizes = px(look, /font(?:-size)?: ?(?:min\()?([\d.]+)px/g);
  expect([...sizes].sort((x, y) => x - y)).toEqual([16, 18, 20, 24, 28, 30, 34, 36]);
  for (const f of ["", "screens"].flatMap((d) =>
    fs.readdirSync(path.join(root, "src/ui", d)).map((x) => path.join("src/ui", d, x)),
  ))
    if (f.endsWith(".tsx"))
      for (const n of px(fs.readFileSync(path.join(root, f), "utf8"), /fontSize: ?"?([\d.]+)/g))
        expect([f, [16, 18, 20, 24].includes(n)]).toEqual([f, true]);
  // 額が 2 つ並ぶ結果の表。列の幅は、中の字の大きさから出す。太字の「99,999円」は、控えの BIZ UDPゴシックで字の 5.13 倍（同梱の書体なら 4.28 倍）で、左に 6 空ける
  const col = /\.res col\.r2 \{ width: calc\((min\(\S+ \S+\)) \* ([\d.]+) \+ ([\d.]+)px\); \}/.exec(
    look,
  );
  expect([...look.matchAll(/\.res td \{ font-size: ([^;]+); \}/g)].at(-1)?.[1]).toBe(col?.[1]);
  expect(look.match(/col\.r2/g)).toHaveLength(1);
  expect(Number(col?.[2])).toBeGreaterThan(5.13);
  expect(Number(col?.[3])).toBeGreaterThanOrEqual(6);
  // 直した所の「取り消す」にも、消すボタンの枠が見える（D-220 の 2）
  expect(look).toMatch(/\n {2}\.unb \{[^}]* border: 1px solid;/);
  // 一覧の文は、左の端に付けない（TD-1956）
  expect(look).toContain("\n  .left tbody td[colspan] { padding-left: 10px; }");
  // 売上の上の帯。窓 960 でも、「12月22日（火）」から「年」までが 1 行に入る
  expect(look).toContain(
    "\n    .days { gap: 5px; } .days button { padding: 0 5px; font-size: 16px; } #stitle { font-size: 20px; ",
  );
  // すぐ読み終えたときに、文字を光らせない（D-220）
  expect(look).toContain("\n  #bootbox.wait { animation: late .3s .5s backwards; }");
  // 保存のたびにちらつかせない（UI-WRITE-D5）
  expect(css(page)).toContain("\n  [inert] { opacity: .45; transition: opacity 0s .5s; }");
});

it("command を呼ぶのは data/ の決まった file だけで、見本を読むのは検査だけ", () => {
  // 検査の版は、裏側が無いので、口を持たない
  expect(fs.readFileSync(app, "utf8")).not.toContain("__TAURI");
  // command の口は、bindings も @tauri-apps/api も、この名のどれかを通る。開発の時だけ動く分岐も、本文で見つける
  const call = /@tauri-apps|bindings|__TAURI/;
  expect('if (import.meta.env.DEV) void import("../lib/bindings");').toMatch(call);
  expect('window.__TAURI_INTERNALS__.invoke("list_products");').toMatch(call);
  const src = path.join(root, "src");
  const uses = (word: RegExp) =>
    fs
      .readdirSync(src, { recursive: true, encoding: "utf8" })
      .filter((f) => /\.[cm]?[jt]sx?$/.test(f) && !/^(lib.bindings\.ts|ui.check\b.*)$/.test(f))
      .filter((f) => word.test(fs.readFileSync(path.join(src, f), "utf8")));
  expect(uses(call).sort()).toEqual(
    // main.tsx は、窓の × を受ける所だけ
    [
      "main.tsx",
      ...["backup", "box", "fail", "goods", "load", "regist", "send"].map((f) => `ui/data/${f}.ts`),
    ],
  );
  expect(uses(/["']\.{1,2}\/.*\bcheck\b/)).toEqual([]);
});

it("全部の組をつなぐまで、配布の build は止まる", async () => {
  const out = path.join(tmp, "dist");
  const vite = path.join(root, "node_modules/vite/bin/vite.js");
  await expect(
    run("node", [vite, "build", "--outDir", out], {
      cwd: root,
      env: { ...process.env, TAURI_ENV_PLATFORM: "windows" },
    }),
  ).rejects.toThrow("店に配る版は作れません");
});

it("別の組の欄へ値を入れる・中身を作り直す所が無い", () => {
  expect(cross(path.join(here, ".."))).toEqual([]);
});
