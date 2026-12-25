import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { Window } from "happy-dom";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { Stepper } from "../parts";
import { read } from "./code";
import { build } from "./compare";

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "parts-"));

// UI-01b・UI-10・UI-14 ほか、全部の画面を見本のデータで開く（D-200）。REQ を満たした印ではない
it("画面の欄・ボタンと覚える物は、全部 kinds.json に在る", async () => {
  const app = path.join(tmp, "app.html");
  await build(app, { MARK: "1" });
  const args = ["--max-old-space-size=512", path.join(import.meta.dirname, "parts.mjs"), app];
  await promisify(execFile)("node", args);
});

it("どこからも呼ばない部品の欄と、どの形で書いた変数も集める", () => {
  const ui = path.join(tmp, "ui");
  fs.mkdirSync(path.join(ui, "data"), { recursive: true });
  const never = `export const Never = () => <b act={"never"}><input /><textarea /></b>;`;
  const vars = `let make: () => null = () => null;
const memo: Record<string, number> = {};
memo.a = 1;
export const cache: string[] = [], fixed = [!memo.a];
const size = { wide: 360 };
Object.assign(size, { wide: 400 });`;
  fs.writeFileSync(path.join(ui, "a.tsx"), `${never}\n${vars}`);
  const other = `import { cache } from "./a";\nlet folded = false;\ncache.unshift("");`;
  fs.writeFileSync(path.join(ui, "data-grid.ts"), other);
  fs.writeFileSync(path.join(ui, "data/x.ts"), "let seed = 0;");
  const kept = ["a make", "a memo", "a cache", "a size", "data-grid folded"];
  const parts = ["a.tsx:1:45 の input", "a.tsx:1:54 の textarea"];
  expect(read(ui)).toEqual({ parts, acts: ["never"], kept });
});

it("1 つの行の同じ名のボタンを見つけ、「−」と「＋」は数えない", async () => {
  const { twice } = await vi.importActual<{ twice: (row: unknown) => unknown }>("./tour.mjs");
  const two = (cells: string) => {
    const { document } = new Window();
    document.body.innerHTML = `<table id="list"><tr><td>${cells}</td></tr></table>`;
    return twice(document.querySelector("tr"));
  };
  const pick = `<button class="pick">選ぶ</button>`;
  expect(two(pick + pick)).toBe("#list button.pick");
  expect(two(pick + renderToStaticMarkup(Stepper({ children: "" })))).toBeUndefined();
});

// 画面の巡回と配置の測りは入れ替え、書き出した page の main と watch をそのまま動かす
it("欠けを測る page は、開き終わる前の例外と、一時の焦点の外れを ERROR にする", async () => {
  const [app, out] = [path.join(tmp, "small.html"), path.join(tmp, "page.html")];
  const script = `if (window.location.hash === "bad") throw new Error("開き終わる前");`;
  fs.writeFileSync(app, `<html><head></head><body><script>${script}</script></body></html>`);
  await promisify(execFile)("node", [path.join(import.meta.dirname, "overflow.mjs"), app, out]);
  const swap = "\nselfCheck = () => []; run = window.steps;\nmain(";
  const page = fs.readFileSync(out, "utf8").replace("\nmain(", () => swap);
  const lost = "ERROR 測っている間に、ほかの窓か番地の欄を押した";
  const result = async (scene: string, at?: "page" | "frame", focus = true) => {
    const settings = {
      enableJavaScriptEvaluation: true,
      suppressInsecureJavaScriptEnvironmentWarning: true,
    };
    const top = new Window({ settings });
    const steps = async (open: (scene: string) => Promise<Window>) => {
      const frame = await open(scene);
      const w = at === "page" ? top : frame;
      top.document.hasFocus = () => focus;
      if (at) w.dispatchEvent(new w.Event("blur"));
      top.document.hasFocus = () => true; // 結果が出る前に戻る
      return { out: [], lost: [] };
    };
    Object.assign(top, { steps }).document.write(page);
    const text = () => top.document.querySelector("pre")?.textContent ?? "";
    const said = await vi.waitUntil(() => /^(DONE|ERROR .*)$/m.exec(text())?.[0]);
    await top.happyDOM.close();
    return said;
  };
  expect(await result("bad")).toBe("ERROR 画面の中で例外 Error: 開き終わる前");
  expect(await result("", "page", false)).toBe(lost);
  expect(await result("", "frame", false)).toBe(lost);
  expect(await result("", "page")).toBe("DONE"); // page と中の画面の間の移動
  expect(await result("", "frame")).toBe("DONE");
});
