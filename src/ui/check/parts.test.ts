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

type Keep = (walk: () => Promise<void>) => Promise<void>;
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

// 部品の代わりに字を渡した元の関数と、落ち方も文も同じになる。部品が元の関数に渡ると、違いの説明を作るうちにメモリの上限に当たる
it("検査が画面の部品をそのまま比べても、元の関数には短い字だけが渡る", async () => {
  const code = `
import assert from "node:assert";
import { Window } from "happy-dom";
const was = { ...assert };
const leaked = [];
const hasPart = (v) =>
  typeof v?.nodeType === "number" || (Array.isArray(v) && Object.values(v).some(hasPart));
for (const key of Object.keys(was).filter((k) => /equal$/i.test(k)))
  assert[key] = (...args) => {
    if (!hasPart(args)) return was[key](...args);
    leaked.push(key);
    throw new Error("部品が渡った");
  };
await import(process.argv[1]);
const d = new Window().document;
d.body.innerHTML = '<input id="hq"><b class="x"></b><i></i>';
const names = ['<input id="hq"> #1', '<b class="x"> #2', '<i> #3'];
const custom = new TypeError("渡した Error");
const bad = {
  get value() {
    throw new RangeError("比べる途中");
  },
};
const add = (list, more) => Object.assign(list, more);
const all = {
  AssertionError: [
    (a, q, b) => a.equal(q, b),
    ({ strictEqual: same }, q, b, i) => same(q, i, "焦点"),
    (a, q, b) => a.deepEqual([1, [q]], [1, [b]]),
    (a, q) => a.deepEqual([q, 1], [q, 2]),
    (a, q, b) =>
      a.deepStrictEqual(
        q,
        b,
      ),
    (a, q) => a.equal(q, null),
    ({ strictEqual: same }, q) => same(null, q),
    (a, q) => a.notEqual(q, q),
    (a, q) => a.strictEqual([q], [q]),
    (a, q) => a.deepStrictEqual([q], null),
    (a, q) => a.deepStrictEqual([[q]], [null]),
    (a, q) => a.deepStrictEqual(undefined, [[q]]),
    (a, q, b) => a.deepStrictEqual([q, , ], [q, b]),
    (a, q) => a.deepStrictEqual([q, undefined], [q, , ]),
    (a, q) => a.deepStrictEqual(add([q], { more: 1 }), add([q], { more: 2 })),
    (a, q, b) => a.deepEqual(add([1], { more: q }), add([1], { more: b })),
    (a) => a.notDeepStrictEqual({ nodeType: "x" }, { nodeType: "x" }),
  ],
  TypeError: [
    (a, q) => a.notEqual(q),
    (a, q, b) => a.equal(q, b, custom),
  ],
  RangeError: [(a, q) => a.notDeepEqual([q, bad], [q, { value: 1 }])],
  通った: [
    (a, q) => a.equal(q, q),
    ({ strictEqual: same }) => same(d.querySelector("u"), null),
    (a, q) => a.deepEqual([1, [q]], [1, [q]]),
    (a, q, b) => a.notStrictEqual(q, b),
    (a, q, b) => a.notDeepEqual([q], [b]),
    (a, q, b, i, list = [q]) => a.strictEqual(list, list),
  ],
};
const told = (f, ...args) => {
  try {
    f(...args);
    return "通った";
  } catch (e) {
    return e.name + ": " + e.message;
  }
};
const wrong = [];
for (const [want, list] of Object.entries(all))
  for (const f of list) {
    const got = told(f, assert, ...d.body.children);
    const plain = told(f, was, ...names);
    if (got !== plain || !got.startsWith(want)) wrong.push([String(f), got, plain]);
  }
console.log(JSON.stringify({ leaked, wrong }));
`;
  const args = ["--max-old-space-size=512", "--input-type=module", "-e", code];
  const { stdout } = await promisify(execFile)("node", [
    ...args,
    path.join(import.meta.dirname, "assert.mjs"),
  ]);
  expect(JSON.parse(stdout)).toEqual({ leaked: [], wrong: [] });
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

// 回る道と自己検査は入れ替え、大きさは 1 つにし、字は全部 1 つの箱に描いた形にする。ほかは、書き出した page をそのまま動かす
it("欠けを測る page は、測れていなければ ERROR にし、知らせの字が違う面も測る", async () => {
  const [app, out] = [path.join(tmp, "small.html"), path.join(tmp, "page.html")];
  const script = `if (window.location.hash === "bad") throw new Error("開き終わる前");`;
  const table = `<table class="res tall"><tr><td>99,999円</td></tr></table>`;
  const body = `<div id="grip" aria-valuenow="280" aria-valuemax="480"></div>
<main id="a"><p></p><div id="gpane">${table}</div><div id="lpane">${table}</div><div id="kdone">${table}</div></main>
<main id="b" hidden></main><dialog id="c">窓</dialog>`;
  fs.writeFileSync(app, `<html><head></head><body>${body}<script>${script}</script></body></html>`);
  await promisify(execFile)("node", [path.join(import.meta.dirname, "overflow.mjs"), app, out]);
  const swap =
    "\nWINS.length = 0; MUST.splice(0, 99, ...window.must); SIZES.splice(0, 9, [1024, 768, 280]); selfCheck = () => [window.check]; tour = window.walk;\nmain(";
  const base = fs.readFileSync(out, "utf8").replace("\nmain(", () => swap);
  const result = async (
    scene: string,
    {
      at = "",
      mid = "", // この画面を測っている途中で外れる
      focus = true,
      ids = "abc",
      again = "", // 焦点が外れてやり直した道が通る画面。空なら ids
      sizes = "[1024, 768, 280]",
      stop = false,
      times = 1, // 焦点が外れる回数
      flash = false, // 「在庫より多い」が、page が手を離すとすぐ変わる
      hash = "",
      check = "自己検査 合格: 見本",
      must = [] as [string, string, string, number][],
      edit = undefined as ((d: Document) => void) | undefined,
    } = {},
  ) => {
    const settings = {
      enableJavaScriptEvaluation: true,
      suppressInsecureJavaScriptEnvironmentWarning: true,
    };
    const top = new Window({ settings, url: `http://localhost/${hash}` });
    type Visit = (w: Window, id: string) => Promise<void>;
    type Open = (scene: string) => Promise<Window>;
    let flashed = 0; // 「在庫より多い」の間に測った字
    let late = 0; // 焦点が外れたまま測り終えた面
    let turns = 0; // 2 周を通した、歩いた回数
    const walk = (open: Open, _: unknown, visit: Visit, { keep }: { keep: Keep }) =>
      keep(() => once(open, visit, turns++ < times));
    const once = async (open: Open, visit: Visit, first: boolean) => {
      const frame = await open(scene);
      // 本物の browser では、場面どうしが page の sessionStorage を共用する
      if (top.sessionStorage.length) throw new Error("前の場面の値が残っている");
      top.sessionStorage.setItem("restored", "戻した結果");
      const w = at === "page" ? top : frame;
      const blur = () => {
        if (!first) return;
        top.document.hasFocus = () => focus;
        w.dispatchEvent(new w.Event("blur"));
      };
      if (at && !mid) blur();
      if (stop && (first || focus)) throw new Error("道の途中");
      const d = frame.document;
      const box = { left: 0, top: 0, right: 9, bottom: 9 };
      let now = "";
      (frame as unknown as typeof globalThis).Range.prototype.getClientRects = () => {
        if (mid && now === mid) blur(); // 面を測っている途中
        if (flash && d.querySelector("p")?.textContent === "在庫より多い") {
          flashed++;
          for (const from = Date.now(); Date.now() - from < 45; ); // 手を離すまで待たせる
        }
        return [box] as unknown as DOMRectList;
      };
      const m = {
        fontBoundingBoxAscent: 9,
        actualBoundingBoxAscent: 9,
        actualBoundingBoxDescent: 0,
      };
      frame.HTMLCanvasElement.prototype.getContext = () => ({ measureText: () => m }) as never;
      edit?.(d as unknown as Document);
      for (const id of first ? ids : again || ids) {
        now = id;
        for (const m of d.querySelectorAll("main")) m.hidden = m.id !== id;
        d.querySelector("dialog")?.toggleAttribute("open", id === "c");
        for (const text of id === "a" ? ["", "在庫より多い", "あと1個", "あと2個"] : [""]) {
          const p = d.querySelectorAll("p")[0];
          if (text) p.textContent = text;
          if (flash && text === "在庫より多い") setTimeout(() => (p.textContent = "変わった"));
          await visit(frame, id);
          if (!top.document.hasFocus()) late++;
        }
      }
    };
    const page = base.replace("[1024, 768, 280]", sizes);
    // 書体が読めなくても止まらず、自己検査まで進む
    const fonts = { load: () => Promise.reject(new Error("書体が読めない")) };
    Object.defineProperty(top.document, "fonts", { value: fonts });
    Object.assign(top, { walk, check, must }).document.write(page);
    const text = () => top.document.querySelector("pre")?.textContent ?? "";
    let waits = 0;
    const said = await vi.waitUntil(
      () => {
        if (text().includes("この page を押してください")) {
          waits++;
          top.document.hasFocus = () => true;
        }
        return /^(DONE|ERROR .*)$/m.exec(text())?.[0];
      },
      { timeout: 20000 },
    );
    const faces = /測った面 (\d+)/.exec(text())?.[1];
    const redo = /測り直した回数 (\d+)/.exec(text())?.[1];
    const left = top.document.body.children.length; // 終わったら、結果だけが残る
    await top.happyDOM.close();
    expect(waits > 0).toBe(!!at && !focus);
    expect(late).toBe(0);
    if (flash) expect(flashed).toBeGreaterThanOrEqual(2 * 3 * 4); // 2 周、文字 3 段、字 4 つ
    if (said !== "DONE") return said;
    expect(left).toBe(1);
    return `DONE ${faces}${redo === "0" ? "" : `、測り直し ${redo}`}`;
  };
  const done = "DONE 10"; // a の「知らせ無し・多い・あと9個」と、b と c を、2 周
  expect(await result("bad")).toBe("ERROR 画面の中で例外 Error: 開き終わる前");
  // 焦点が外れたら、戻るのを待って測り直す。測った面は、数え直さない
  const away = { focus: false };
  for (const at of ["page", "frame"]) {
    expect(await result("", { at, ...away })).toBe(`${done}、測り直し 1`);
    expect(await result("", { at, ...away, mid: "c" })).toBe(`${done}、測り直し 1`);
    expect(await result("", { at, ...away, times: 3 })).toBe(`${done}、測り直し 3`);
    expect(await result("", { at, ...away, stop: true })).toBe(`${done}、測り直し 1`); // 外れたせいで止まった道
  }
  expect(await result("", { stop: true })).toBe("ERROR Error: 道の途中");
  // 画面に順番を返すと変わる面も、全部の大きさで測る
  expect(await result("", { flash: true })).toBe(done);
  expect(await result("", { at: "page" })).toBe(done); // page と中の画面の間の移動
  expect(await result("", { at: "frame" })).toBe(done);
  expect(await result("", { ids: "ac" })).toBe("ERROR 測れなかった画面と窓: b");
  expect(await result("", { ids: "ab" })).toBe("ERROR 測れなかった画面と窓: c");
  // 測っている途中で外れ、やり直した道が通らなかった画面は、測ったことにならない
  const tables = (d: Document) => {
    d.querySelector("#a p")?.replaceChildren("a の初めの字"); // 字が無いと、測る途中が無い
    d.querySelector("#b")?.append(...d.querySelectorAll("#a > div"));
  };
  expect(await result("", { at: "page", ...away, mid: "a", again: "bc", edit: tables })).toBe(
    "ERROR 測れなかった画面と窓: a",
  );
  // 決めた後の結果（D-215）は、画面を開いただけでは測ったことにならない。右の枠の表は、幅 280 と 5 桁の額も要る
  const [tag, reg, bulk] = ["値札の結果", "レジ合わせの結果", "まとめて登録の結果"];
  const miss = (css: string) => (d: Document) => d.querySelector(css)?.remove();
  const text = (css: string, v: string) => (d: Document) =>
    d.querySelector(css)?.replaceChildren(v);
  for (const [edit, lost] of [
    [miss("#kdone"), bulk],
    [miss("#kdone table"), bulk],
    [miss("#gpane .res"), tag],
    [miss("#lpane .res"), reg],
    [text("#gpane td", "9,999円"), tag],
    [text("#gpane td", "999,999円"), tag],
    [text("#lpane td", "9,999円"), reg],
    [text("#lpane td", "999,999円"), reg],
  ] as const)
    expect(await result("", { edit })).toBe(`ERROR 測れなかった画面と窓: ${lost}`);
  // 決めた字の部品が、決めた数だけ在る面を測っていなければ ERROR
  const need = (css: string, v: string, n: number): [string, string, string, number][] => [
    ["額の升", css, v, n],
  ];
  expect(await result("", { must: need("#a td", "^\\d\\d,", 3) })).toBe(done);
  for (const must of [need("#a td", "^\\d\\d,", 4), need("#a td", "^,", 1), need("#b td", ".", 1)])
    expect(await result("", { must })).toBe("ERROR 測れなかった画面と窓: 額の升");
  // 結果が窓の後ろに在るだけでは、測ったことにならない
  const behind = (d: Document) => {
    d.body.append(...d.querySelectorAll("#gpane, #lpane, #kdone"));
  };
  expect(await result("", { ids: "c", edit: behind })).toBe(
    `ERROR 測れなかった画面と窓: ${bulk}、${tag}、${reg}、a、b`,
  );
  expect(await result("", { check: "自己検査 不合格: 見本" })).toBe("ERROR 自己検査が不合格");
  // 大きさを 1 つだけ測る
  expect(await result("", { hash: "#1024x768-280" })).toBe(done);
  expect(await result("", { hash: "#1024x768-360" })).toBe(
    "ERROR 番地の終わりの大きさ「1024x768-360」が無い",
  );
  // 右の枠が、指定と、出せる上限の小さいほうの幅にならなければ ERROR
  const sizes = "[1024, 768, 280], [1024, 768, 360]";
  const grip = (now: number, max: number) => (d: Document) => {
    d.querySelector("#grip")?.setAttribute("aria-valuenow", String(now));
    d.querySelector("#grip")?.setAttribute("aria-valuemax", String(max));
  };
  const stuck = (want: number) => `ERROR 右の枠の幅が ${want} にならない`;
  const hash = "#1024x768-360";
  expect(await result("", { edit: grip(281, 480) })).toBe(stuck(280));
  expect(await result("", { sizes })).toBe(stuck(360));
  expect(await result("", { sizes, hash })).toBe(stuck(360));
  expect(await result("", { sizes, hash, edit: grip(360, 480) })).toBe(done);
  expect(await result("", { sizes, hash, edit: grip(320, 320) })).toBe(done);
});

it("見本の裏側は、戻した返事に、選んだ物の時刻を入れる", async () => {
  vi.stubGlobal("window", new Window());
  const { commands } = await import("./sample/back");
  const { data } = (await commands.listMediumBackups()) as {
    data: { file_path: string; created_at: string }[];
  };
  const { file_path: backup_path, created_at } = data[1];
  expect(await commands.restoreBackup({ backup_path })).toMatchObject({
    data: { backup_created_at: created_at },
  });
});
