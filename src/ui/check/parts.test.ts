import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { Window } from "happy-dom";
import { createElement as h } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { Btn, Field, Stepper } from "../parts";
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
  const never = `export const Never = () => <b><input /><textarea /><Btn act="back" /><Undo /><Stepper /></b>;`;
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
  const parts = ["31 の input", "40 の textarea", "52 の Btn", "70 の Undo", "78 の Stepper"].map(
    (x) => `a.tsx:1:${x}`,
  );
  expect(read(ui)).toEqual({ parts, kept });
});

// 部品のまま比べると、落ちたときに Node が違いの説明を作り続け、10GB を超えて PC ごと止まる。真偽で比べる
it("検査は、画面の部品をそのまま assert へ渡さない", () => {
  const raw =
    /(?:\beq|[eE]qual)\((?:\w+\.activeElement,|[^;]*?(?:querySelector|closest)\([^()]*\), ?null\))/;
  // ponytail: 18 と 21 は、復元の画面の PR が同じ形に直す。それが main に入ったら、この 1 行を外す
  const later = /check(18|21)\.mjs$/;
  const files = fs.globSync("**/*.mjs", { cwd: import.meta.dirname }).filter((f) => !later.test(f));
  expect(files).toContain(path.join("mock", "checks", "check24.mjs"));
  const bad = files.filter((f) =>
    raw.test(fs.readFileSync(path.join(import.meta.dirname, f), "utf8")),
  );
  expect(bad).toEqual([]);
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

// どの画面も初めは隠れて描かれ、開いたときに中身が替わる
it("隠れている間だけ在ったボタンと欄は、出たと数えない", async () => {
  const { callsOf } = await vi.importActual<{ callsOf: (root: unknown) => Set<string> }>(
    "./tour.mjs",
  );
  const window = new Window();
  vi.stubGlobal("window", window); // react-dom は、読み込むときと、描き終えた後にも見るので、戻さない
  vi.stubGlobal("document", window.document);
  const { createRoot } = await import("react-dom/client");
  const { flushSync } = await import("react-dom");
  const box = window.document.createElement("div");
  const root = createRoot(box as unknown as HTMLElement);
  const call = (at: string) => ({ "data-call": at });
  const draw = (n: number) => {
    const [btn, field] = [`Btn ${n}`, `Field ${n}`];
    const all = [
      h(Btn, { act: "extra", children: "確認", key: "b", ...call(btn) }),
      h(Field, { key: "f", ...call(field) }),
    ];
    flushSync(() => {
      root.render(h("div", { hidden: n === 0 }, all));
    });
    return [...callsOf(box)];
  };
  expect(draw(0)).toEqual([]);
  for (const n of [1, 2, 3]) expect(draw(n)).toEqual([`Btn ${n}`, `Field ${n}`]);
});

// 回る道と自己検査は入れ替え、大きさは 1 つにし、測りは飛ばす。ほかは、書き出した page をそのまま動かす
it("欠けを測る page は、測れていなければ ERROR にし、知らせの字が違う面も測る", async () => {
  const [app, out] = [path.join(tmp, "small.html"), path.join(tmp, "page.html")];
  const script = `if (window.location.hash === "bad") throw new Error("開き終わる前");`;
  const table = `<table class="res tall"><tr><td>99,999円</td></tr></table>`;
  const body = `<div id="grip" aria-valuenow="280"></div>
<main id="a"><p></p><div id="gpane">${table}</div><div id="lpane">${table}</div><div id="kdone"></div></main>
<main id="b" hidden></main><dialog id="c"></dialog>`;
  fs.writeFileSync(app, `<html><head></head><body>${body}<script>${script}</script></body></html>`);
  await promisify(execFile)("node", [path.join(import.meta.dirname, "overflow.mjs"), app, out]);
  const swap =
    "\nWINS.length = 0; SIZES.splice(0, 9, [1024, 768, 280]); measure = () => {}; selfCheck = () => [window.check]; tour = window.walk;\nmain(";
  const page = fs.readFileSync(out, "utf8").replace("\nmain(", () => swap);
  const lost = "ERROR 測っている間に、ほかの窓か番地の欄を押した";
  const result = async (
    scene: string,
    {
      at = "",
      focus = true,
      ids = "abc",
      stop = false,
      check = "自己検査 合格: 見本",
      edit = undefined as ((d: Document) => void) | undefined,
    } = {},
  ) => {
    const settings = {
      enableJavaScriptEvaluation: true,
      suppressInsecureJavaScriptEnvironmentWarning: true,
    };
    const top = new Window({ settings });
    type Visit = (w: Window, id: string) => Promise<void>;
    const walk = async (open: (scene: string) => Promise<Window>, _: unknown, visit: Visit) => {
      const frame = await open(scene);
      const w = at === "page" ? top : frame;
      top.document.hasFocus = () => focus;
      if (at) w.dispatchEvent(new w.Event("blur"));
      top.document.hasFocus = () => true; // 結果が出る前に戻る
      if (stop) throw new Error("道の途中");
      const d = frame.document;
      edit?.(d as unknown as Document);
      for (const id of ids) {
        for (const m of d.querySelectorAll("main")) m.hidden = m.id !== id;
        d.querySelector("dialog")?.toggleAttribute("open", id === "c");
        for (const text of id === "a" ? ["", "在庫より多い", "あと1個", "あと2個"] : [""]) {
          if (text) d.querySelectorAll("p")[0].textContent = text;
          await visit(frame, id);
        }
      }
    };
    Object.assign(top, { walk, check }).document.write(page);
    const text = () => top.document.querySelector("pre")?.textContent ?? "";
    const said = await vi.waitUntil(() => /^(DONE|ERROR .*)$/m.exec(text())?.[0]);
    const faces = /測った面 (\d+)/.exec(text())?.[1];
    await top.happyDOM.close();
    return said === "DONE" ? `DONE ${faces}` : said;
  };
  const done = "DONE 10"; // a の「知らせ無し・多い・あと9個」と、b と c を、2 周
  expect(await result("bad")).toBe("ERROR 画面の中で例外 Error: 開き終わる前");
  expect(await result("", { at: "page", focus: false })).toBe(lost);
  expect(await result("", { at: "frame", focus: false })).toBe(lost);
  // 焦点が外れて道が止まったら、そちらを先に言う
  const stop = { focus: false, stop: true };
  expect(await result("", { at: "page", ...stop })).toBe(`${lost}。その後、Error: 道の途中`);
  expect(await result("", stop)).toBe("ERROR Error: 道の途中");
  expect(await result("", { at: "page" })).toBe(done); // page と中の画面の間の移動
  expect(await result("", { at: "frame" })).toBe(done);
  expect(await result("", { ids: "ac" })).toBe("ERROR 測れなかった画面と窓: b");
  expect(await result("", { ids: "ab" })).toBe("ERROR 測れなかった画面と窓: c");
  // 決めた後の結果（D-215）は、画面を開いただけでは測ったことにならない。右の枠の表は、幅 280 と 5 桁の額も要る
  const [tag, reg, bulk] = ["値札の結果", "レジ合わせの結果", "まとめて登録の結果"];
  const miss = (css: string) => (d: Document) => d.querySelector(css)?.remove();
  const text = (css: string, v: string) => (d: Document) =>
    d.querySelector(css)?.replaceChildren(v);
  for (const [edit, lost] of [
    [miss("#kdone"), bulk],
    [miss("#gpane .res"), tag],
    [miss("#lpane .res"), reg],
    [text("#gpane td", "9,999円"), tag],
    [text("#lpane td", "9,999円"), reg],
    [
      (d: Document) => d.querySelector("#grip")?.setAttribute("aria-valuenow", "281"),
      `${tag}、${reg}`,
    ],
  ] as const)
    expect(await result("", { edit })).toBe(`ERROR 測れなかった画面と窓: ${lost}`);
  expect(await result("", { check: "自己検査 不合格: 見本" })).toBe("ERROR 自己検査が不合格");
});
