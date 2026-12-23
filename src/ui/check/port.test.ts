import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { beforeAll, describe, expect, it } from "vitest";
import { cross } from "./cross";

const here = import.meta.dirname;
const root = path.join(here, "../../..");
const mock = path.join(here, "mock/nimotsu-45.html");
const checks = fs.readdirSync(path.join(here, "mock/checks")).sort();
const seeds = Array.from({ length: 24 }, (_, k) => k); // 左の目次は 12 項目。1 項目に 2 通り
const run = promisify(execFile);
let tmp = "";
let app = "";

/** 1 本流し、操作のたびの「画面全体と、起きたこと」を 1 行ずつ返す。中で落ちれば、ここで落ちる */
async function record(script: string, page: string, seed: number, full = -1) {
  const name = `${path.basename(script)}.${String(seed)}.${path.basename(page)}.${String(full)}`;
  const out = path.join(tmp, name);
  await run("node", ["--import", path.join(here, "record.mjs"), script, page], {
    cwd: root,
    env: { ...process.env, REC: out, SEED: String(seed), STEPS: "500", FULL: String(full) },
  });
  return fs.readFileSync(out, "utf8").trimEnd().split("\n");
}
async function same(script: string, seed = 0) {
  const both = (full?: number) =>
    Promise.all([mock, app].map((page) => record(script, page, seed, full)));
  const [a, b] = await both();
  expect(a.length).toBeGreaterThan(10);
  const at = a.findIndex((x, k) => x !== b[k]);
  if (at >= 0) {
    const [x, y] = await both(at);
    expect(JSON.parse(y[at] ?? "null")).toEqual(JSON.parse(x[at]));
    throw new Error(`${String(at)} 番目の操作で違った。流し直すと同じになる（時々起きる違い）`);
  }
  expect(b.length).toBe(a.length);
}

beforeAll(async () => {
  tmp = fs.mkdtempSync(path.join(os.tmpdir(), "port-"));
  app = path.join(tmp, "app.html");
  await run("node", [path.join(here, "build.mjs"), app], {
    cwd: root,
    env: { ...process.env, NODE_ENV: "production" },
  });
  return () => {
    fs.rmSync(tmp, { recursive: true });
  };
});

describe("下絵 45 と同じに動く", () => {
  it("検査は 19 本ある", () => {
    expect(checks).toHaveLength(19);
  });
  it.concurrent.each(checks)("検査 19 本を直さずに流し、操作のたびに同じ: %s", async (f) => {
    await same(path.join(here, "mock/checks", f));
  });
  it.concurrent("19 本と乱数が通らない操作のたびに同じ", async () => {
    await same(path.join(here, "steps.mjs"));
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
