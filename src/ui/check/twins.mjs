// 検査 19 本・steps.mjs・乱数が通らない操作。どの場面を流すかは SEED で選ぶ（twins.test.ts）。
// record.mjs と組にして、下絵とアプリを操作のたびに比べる。
import assert from "node:assert";
import fs from "node:fs";
import { Window } from "happy-dom";
import { yes } from "./yes.mjs";

const html = fs.readFileSync(process.argv[2], "utf8");
const script = /<script>([\s\S]*)<\/script>/.exec(html);
// 画面の中の例外は、window の error にせず、押した所へそのまま返す
const w = new Window({
  url: "http://localhost/",
  settings: { errorCapture: "disabled" },
});
w.document.write(html.replace(script[0], ""));
new Function("window", "document", script[1])(w, w.document);
const d = w.document;
const $ = (id) => d.getElementById(id);
const click = (e) => {
  assert.ok(e, "押す所が無い");
  e.dispatchEvent(new w.MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
};
const button = (at, text) =>
  [...at.querySelectorAll("button")].find((b) => b.textContent.trim().startsWith(text));
const press = (id, text) => click(button($(id), text));
const nav = (text) => click(button(d.querySelector("nav"), text));
const put = (e, v) => {
  assert.ok(e, "打つ所が無い");
  e.value = String(v);
  e.dispatchEvent(new w.Event("input", { bubbles: true }));
};
const enter = (e) => {
  const init = { key: "Enter", bubbles: true, cancelable: true };
  e.dispatchEvent(new w.KeyboardEvent("keydown", init));
};

/** 同じ名の商品を 2 つ登録する */
const twins = () => {
  nav("商品を登録");
  press("gpane", "まとめて登録");
  const paste = new w.Event("paste", { bubbles: true, cancelable: true });
  const lines = [
    ["品名", "JAN", "売価", "原価", "単位", "部門"],
    ["同名糸", "12345678", 300, 200, "玉", "毛糸"],
    ["同名糸", "12345679", 400, 200, "玉", "毛糸"],
  ];
  paste.clipboardData = { getData: () => lines.map((x) => x.join("\t")).join("\n") };
  $("klist").querySelector("[data-c=jan]").dispatchEvent(paste);
  click($("kgo"));
  yes($);
};
const SCENES = [
  /** 棚卸しで、同じ名の商品の 2 行目を押す・打つ */
  () => {
    twins();
    nav("棚卸し");
    put($("tq"), "糸");
    const twin = () => [...$("tlist").children].filter((r) => r.dataset.name === "同名糸")[1];
    const other = () => [...$("tlist").children].find((r) => r.dataset.name !== "同名糸");
    click(twin().querySelector("td"));
    put(twin().querySelector("input"), 99999);
    click(other().querySelector("td"));
    click(twin().querySelector("input"));
    put(twin().querySelector("input"), 7);
    enter(twin().querySelector("input"));
    press("take", "全部");
    click(twin().querySelector("td"));
    click(other().querySelector("td"));
  },
  /** 売価の一括変更で、同じ名の商品の 2 つ目の候補を押し、リストに残りを足す */
  () => {
    twins();
    nav("売価の一括変更");
    put($("xq"), "同名糸");
    click($("xhits").querySelectorAll("button")[1]);
    put($("xq"), "同名糸");
    for (const b of $("xhits").querySelectorAll("button")) click(b);
    put($("xlist").querySelector("[data-f=price]"), 500);
    click($("xgo"));
    yes($);
  },
  /** 取引先をまとめた後、名を直さずに直すボタンを押し、取り消す */
  () => {
    const merge = () => {
      press("vpane", "ほかのメーカーとまとめる");
      click($("vpane").querySelector("[data-act=vto]"));
      press("vpane", "まとめる");
    };
    nav("取引先");
    merge();
    press("vpane", "この名前に直す");
    try {
      press("vpane", "まとめたのを取り消す");
    } catch {
      // 下絵は、戻す物が無いので例外で止まり、画面は変わらない
    }
    nav("取引先");
    merge();
    put($("vpane").querySelector("[data-vr]"), "");
    press("vpane", "この名前に直す");
    merge();
    press("vpane", "まとめたのを取り消す");
  },
  /** 何も打たずに登録を押す。焦点の移った順は、record.mjs が残さないので body に書いて比べる */
  () => {
    d.addEventListener("focusin", (e) => {
      d.body.dataset.focused = `${d.body.dataset.focused ?? ""} ${e.target.id}`;
    });
    nav("商品を登録");
    press("gpane", "1つずつ登録");
    click($("rgo"));
    for (const [id, v] of [
      ["rprice", 300],
      ["rname", "糸"],
      ["rlow", 123456],
      ["rjan", 123],
      ["rcost", 200],
    ]) {
      put($(id), v);
      click($("rgo"));
    }
  },
];
SCENES[process.env.SEED]();
process.exit(0);
