import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { beforeAll, describe, expect, it } from "vitest";
import { build, compare } from "./compare";
import { cross } from "./cross";

const here = import.meta.dirname;
const root = path.join(here, "../../..");
const mock = path.join(here, "mock/nimotsu-45.html");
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
  "一括変更の境、保存の失敗、戻した後",
  "売価が空の商品",
  "まとめて登録の 40 商品と CSV",
  "値札・レジ・在庫なしと、窓を出さない保存",
].map((name, scene): [string, number] => [name, scene]);

describe("下絵 45 と同じに動く", () => {
  it("検査は 19 本ある", () => {
    expect(checks).toHaveLength(19);
  });
  it.concurrent.each(checks)("検査 19 本を流し、操作のたびに同じ: %s", async (f) => {
    await same(path.join(here, "mock/checks", f));
  });
  it.concurrent("19 本と乱数が通らない操作のたびに同じ", async () => {
    await same(path.join(here, "steps.mjs"));
  });
  it.concurrent.each(windows)("確認の窓（D-207）、操作のたびに同じ: %s", async (_, scene) => {
    await same(path.join(here, "confirm.mjs"), scene);
  });
  it.concurrent.each(seeds)("乱数の操作のたびに同じ: 種 %i", async (seed) => {
    await same(path.join(here, "walk.mjs"), seed);
  });
});

it("CSS は、足した所を除いて下絵のまま", () => {
  // 置いてある next.css でなく、入口から実際に取り込まれたものを見る。足した所も、書いてあるとおりの文だけを許す
  const page = fs.readFileSync(app, "utf8").split("<script>")[0];
  const css = (html: string) => /<style>([\s\S]*)<\/style>/.exec(html)?.[1];
  const mine = `  /* ここから下だけが、下絵に足したもの */
  #root { display: contents; }
  /* 見本をアプリから外す PR で、一緒に消す */
  body::after { content: "作りかけの版です。データは見本で、保存されません"; position: fixed; left: 50%; top: 0; transform: translateX(-50%); padding: 0 12px; background: #ffc800; color: #111; font-size: 13px; pointer-events: none; z-index: 9; }
`;
  expect(css(page)).toBe(
    `${String(css(fs.readFileSync(mock, "utf8").split("<script>")[0]))}${mine}`,
  );
  expect(page.match(/<style|<link/g)).toHaveLength(1);
});

it("画面が見本のデータの間は、入口から読む code のどこからも command を呼ばない", () => {
  // command の口は、bindings も @tauri-apps/api も、この名の 1 つを通る
  expect(fs.readFileSync(app, "utf8")).not.toContain("__TAURI");
  // 開発の時だけ動く分岐は、まとめた JS から消える。本文も見る
  const calls = (text: string) => /@tauri-apps|bindings|__TAURI/.test(text);
  const dev = (call: string) => `if (import.meta.env.DEV) void ${call};`;
  expect(calls(dev('import("../lib/bindings")'))).toBe(true);
  expect(calls(dev('window.__TAURI_INTERNALS__.invoke("list_products")'))).toBe(true);
  const src = path.join(root, "src");
  const used = fs
    .readdirSync(src, { recursive: true, encoding: "utf8" })
    .filter((f) => /\.[cm]?[jt]sx?$/.test(f) && !/^(lib.bindings\.ts|ui.check\b.*)$/.test(f))
    .filter((f) => calls(fs.readFileSync(path.join(src, f), "utf8")));
  expect(used).toEqual([]);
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
