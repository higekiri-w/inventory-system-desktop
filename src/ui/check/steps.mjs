// 検査 19 本と乱数が通らない操作を、決まった順に流す。record.mjs と組にして、下絵と移植を比べる。
import assert from "node:assert";
import fs from "node:fs";
import { Window } from "happy-dom";

const html = fs.readFileSync(process.argv[2], "utf8");
const script = /<script>([\s\S]*)<\/script>/.exec(html);
const dept = "手芸等材料";
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** 新しく開いた画面と、名で押す・打つ道具。scene は見本の場面 */
function open(scene = "") {
  const w = new Window({ url: `http://localhost/${scene}` });
  w.document.write(html.replace(script[0], ""));
  w.print = () => {};
  new Function("window", "document", script[1])(w, w.document);
  const d = w.document;
  const $ = (id) => d.getElementById(id);
  const click = (e, detail = 1) => {
    assert.ok(e, "押す所が無い");
    e.dispatchEvent(new w.MouseEvent("click", { bubbles: true, cancelable: true, detail }));
  };
  const button = (at, text) =>
    [...at.querySelectorAll("button")].find((b) => b.textContent.trim().startsWith(text));
  return {
    w,
    d,
    $,
    click,
    nav: (text) => click(button(d.querySelector("nav"), text)),
    press: (id, text) => click(button($(id), text)),
    row: (id, text) =>
      click([...$(id).children].find((r) => r.textContent.includes(text))?.querySelector("td")),
    put: (e, v) => {
      assert.ok(e, "打つ所が無い");
      e.value = String(v);
      e.dispatchEvent(new w.Event("input", { bubbles: true }));
    },
  };
}

const HOUSE = "12月22日";
const ZIP = "ファスナー";

{
  // 売価の欄を空にしたまま、原価を直す
  const { $, nav, press, row, put } = open();
  nav("仕入れ");
  row("blist", HOUSE);
  row("rows", ZIP);
  press("pane", "売価を変える");
  put($("pane").querySelector("[data-price]"), "");
  press("pane", "原価が違う");
  put($("pane").querySelector("[data-cost]"), 100);
  press("pane", "決める");
  assert.match($("pane").textContent, /円のまま売る/);
}

/** 仕入れから「まとめて登録」を開き、商品を 1 行打つ */
function typeNew({ $, click, nav, row, put, w }) {
  nav("仕入れ");
  row("blist", HOUSE);
  click($("bnew"));
  const box = (c) => $("klist").querySelector(`tr [data-c=${c}]`);
  for (const [c, v] of Object.entries({ name: "しんぴん", price: 300, cost: 200, qty: 2 }))
    put(box(c), v);
  box("dept").value = dept;
  box("dept").dispatchEvent(new w.Event("change", { bubbles: true }));
}
{
  // レジの売価がまだ無い商品で、売価の選び直しをする
  const page = open();
  const { $, click, press, row, put } = page;
  typeNew(page);
  click($("kgo"));
  row("rows", "しんぴん");
  press("pane", "原価が違う");
  put($("pane").querySelector("[data-cost]"), 250);
  press("pane", "決める");
  press("pane", "売価を変える");
  press("pane", "選び直す");
  assert.match($("pane").textContent, /売価.*円/);
}
{
  // 打ちかけの登録を残して、元の仕入れを消す。続きは仕入れでなく、店の商品として登録する
  const page = open();
  const { $, click, nav, press } = page;
  typeNew(page);
  press("trail", "みどり糸店");
  click($("bdel"));
  nav("ホーム");
  click($("todo").querySelector('[data-go="bulk"]'));
  click($("kgo"));
  assert.match($("kwill").textContent, /登録しました/);
}
{
  // 売価を変えた商品の値札を、仕入れの側で替える
  const { $, click, nav, press, row, put } = open();
  nav("商品");
  row("list", ZIP);
  assert.ok($("gpane").querySelector("[data-act=price]"));
  click($("gpane").querySelector("[data-act=price]"));
  put($("gpane").querySelector("[data-job]"), 170);
  click($("ggo"));
  const name = $("gpane").querySelector("h2").textContent;
  nav("仕入れ");
  row("blist", HOUSE);
  $("rows")
    .querySelectorAll("tr")
    .forEach((r) => {
      if (
        name ===
        `${r.children[0].textContent} ${r.children[1].textContent} ${r.children[2].textContent}`
      )
        click(r.children[0]);
    });
  assert.equal($("pane").querySelector("h2").textContent, name);
  press("pane", "売価を変える");
  press("pane", "値札を替えた");
  nav("ホーム");
}
{
  // 続けて 2 回押しても、確かめを飛ばさず、2 回は刷らない
  const { $, click, nav } = open();
  nav("棚卸し");
  for (const n of [1, 2]) click($("tgo"), n);
  nav("在庫の履歴");
  click($("wpaper"));
  for (const n of [1, 2]) click($("pprint"), n);
  nav("売上");
  for (const n of [1, 2, 1, 2]) click($("sgo"), n);
}
{
  // 暦の日を続けて 2 回押すと、その日を開く
  const { w, $, click, nav } = open();
  nav("売上");
  click($("smonth"));
  const day = $("cal").querySelector("[data-d]");
  const at = day.dataset.d;
  click(day);
  $("cal")
    .querySelector(`[data-d="${at}"]`)
    .dispatchEvent(new w.MouseEvent("dblclick", { bubbles: true }));
  assert.ok($("cal").hidden);
}
{
  // 開けないとき。「もう一度開く」は、待ってから同じ所へ戻る
  const { w, d, click, press } = open("#broken");
  const look = () => d.body.dispatchEvent(new w.Event("look"));
  press("bootbox", "もう一度開く");
  await sleep(600);
  look();
  await sleep(900);
  look();
  click(d.querySelector("[data-act=bootpick]"));
  press("bootbox", "この時点に戻す");
}
{
  const { press } = open("#broken");
  press("bootbox", "見本：ふだん");
}
{
  const { nav, press } = open();
  nav("設定");
  press("clist", "見本の場面");
  press("cpane", "使い始めの日");
}
process.exit(0);
