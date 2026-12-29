// steps.mjs・confirm.mjs・shell.mjs・pane.mjs が使う、画面を開く道具
import assert from "node:assert";
import fs from "node:fs";
import { Window } from "happy-dom";
import "./assert.mjs";
import { shown } from "./tour.mjs";

const html = fs.readFileSync(process.argv[2], "utf8");
const script = /<script>([\s\S]*)<\/script>/.exec(html);

/** 前に開いた画面。閉じ終わるのを待たないと、メモリに残る */
let last;
/** 新しく開いた画面と、名で押す・打つ道具。scene は見本の場面、edit は見本の書き換え、store は localStorage の代わり */
export async function open(scene = "", edit = (js) => js, width = 1024, store) {
  await last?.happyDOM.close();
  // 画面の中の例外は、そのまま投げる
  const w = new Window({
    url: `http://localhost/${scene}`,
    width,
    settings: { errorCapture: "disabled" },
  });
  last = w;
  if (store) Object.defineProperty(w, "localStorage", { value: store });
  w.document.write(html.replace(script[0], ""));
  w.print = () => {};
  const later = w.setTimeout.bind(w); // 閉じた後に動かない
  new Function("window", "document", "setTimeout", edit(script[1]))(w, w.document, later);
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
    press: (id, text) => {
      const b = button($(id), text);
      assert.ok(b && shown(b) && !b.disabled, `見えて押せるボタンが無い: ${text}`);
      assert.ok(!b.closest("[inert], fieldset[disabled]"), `止めてある所のボタン: ${text}`);
      click(b);
    },
    row: (id, text) =>
      click([...$(id).children].find((r) => r.textContent.includes(text))?.querySelector("td")),
    put: (e, v) => {
      assert.ok(e, "打つ所が無い");
      e.value = String(v);
      e.dispatchEvent(new w.Event("input", { bubbles: true }));
    },
    enter: (e) => {
      assert.ok(e, "打つ所が無い");
      const init = { key: "Enter", bubbles: true, cancelable: true };
      e.dispatchEvent(new w.KeyboardEvent("keydown", init));
    },
  };
}
