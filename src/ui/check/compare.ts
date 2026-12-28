// 1 本の検査を下絵とアプリの両方に流し、操作のたびに同じかを見る。port.test.ts と、組ごとの速い確かめの両方が使う。
//   node src/ui/check/compare.ts check16 check18 steps 4 19    （数は乱数の種。1 本ずつ流し、違う行だけを出す）
import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const run = promisify(execFile);
const here = import.meta.dirname;
const root = path.join(here, "../../..");
const mock = path.join(here, "mock/nimotsu-46.html");

/** アプリの画面を 1 つの HTML にまとめる。描かないので、書体は中に入れない */
export async function build(app: string, env = {}) {
  await run("node", [path.join(here, "build.mjs"), app], {
    cwd: root,
    env: { ...process.env, NODE_ENV: "production", LINK: "1", ...env },
  });
}
/** 操作のたびの「画面全体と、起きたこと」を 1 行ずつ返す。中で落ちれば、ここで落ちる */
async function record(tmp: string, script: string, page: string, seed: number, full = -1) {
  const out = path.join(tmp, [path.basename(script), seed, path.basename(page), full].join("."));
  await run("node", ["--import", path.join(here, "record.mjs"), script, page], {
    cwd: root,
    env: { ...process.env, REC: out, SEED: String(seed), STEPS: "500", FULL: String(full) },
  });
  return fs.readFileSync(out, "utf8").trimEnd().split("\n");
}
const lines = (text = '["記録が無い",[],""]'): string[] => {
  const [what, calls, dom] = JSON.parse(text) as [string, string[], string];
  return [what, ...calls, ...dom.split("\n")];
};
/** 違わなければ ""。違えば、初めに違った操作の、違う行。画面は数千行あるので、まるごとの差は取らない */
export async function compare(tmp: string, script: string, app: string, seed = 0) {
  const both = (full?: number) =>
    Promise.all([mock, app].map((p) => record(tmp, script, p, seed, full)));
  const [a, b] = await both();
  if (a.length <= 10) return `記録が ${a.length} 行しかない`;
  const at = a.findIndex((x, k) => x !== b[k]);
  if (at < 0) return a.length === b.length ? "" : `アプリだけ、操作が ${b.length - a.length} 多い`;
  const [x, y] = (await both(at)).map((v) => lines(v[at]));
  let from = x.findIndex((l, k) => l !== y[k]);
  if (from < 0 && x.length === y.length)
    return `${at} 番目の操作で違った。流し直すと同じになる（時々起きる違い）`;
  if (from < 0) from = x.length;
  let end = 0; // 後ろから同じ行の数
  while (end < Math.min(x.length, y.length) - from && x.at(-1 - end) === y.at(-1 - end)) end++;
  const part = (v: string[], mark: string) =>
    v
      .slice(from, v.length - end)
      .slice(0, 8)
      .map((l) => `${mark} ${l.trim()}`);
  return [`${at} 番目の操作: ${x[0]}`, ...part(x, "下絵"), ...part(y, "アプリ")].join("\n");
}

if (process.argv[1] === import.meta.filename) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "compare-"));
  const app = path.join(tmp, "app.html");
  await build(app);
  for (const name of process.argv.slice(2)) {
    const seed = /^\d+$/.test(name) ? Number(name) : 0;
    const file = /^\d+$/.test(name) ? "walk" : name;
    const script = path.join(here, file.startsWith("check") ? "mock/checks" : "", `${file}.mjs`);
    const start = Date.now();
    const bad = await compare(tmp, script, app, seed).catch((e: unknown) => String(e));
    console.log(`${bad ? "違う" : "同じ"} ${name} ${Math.round((Date.now() - start) / 1000)}秒`);
    if (bad) {
      console.log(bad);
      process.exitCode = 1;
    }
  }
  fs.rmSync(tmp, { recursive: true });
}
