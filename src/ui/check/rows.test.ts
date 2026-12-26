// @vitest-environment happy-dom
// 200 を超える一覧で、右の面の結果が出ても外れても、行を作り直さない（UI-READ-D6・D-215）。
// 下絵はいつも作り直すので、下絵と比べる検査では見られない。店の版の画面に、商品だけを入れて開く（UI-01a）。REQ を満たした印ではない
import { createRoot } from "react-dom/client";
import { flushSync } from "react-dom";
import { expect, it, vi } from "vitest";
import { items, newItem, saveItem } from "../data/goods";

const $ = (id: string) => document.getElementById(id) as HTMLInputElement;
const rows = () => [...$("list").children];
const head = () => $("gpane").querySelector("h2")?.textContent;
const cur = () => rows().filter((r) => r.classList.contains("cur"));

it("値札の結果が出た時と、行を選んで外れた時に、同じ行のまま印だけが替わる", async () => {
  const name = (k: number) => `糸 ${String(k).padStart(3, "0")}`;
  const blank = {
    kind: "",
    size: "",
    color: "",
    supplier: "",
    unit: "玉",
    base: 1,
    price: 500,
    cost: 300,
  };
  for (let k = 0; k < 201; k++)
    items.push(newItem({ ...blank, name: name(k), group: name(k), no: String(k) }));
  document.body.innerHTML = '<div id="root"></div>';
  const { start } = await import("../start");
  flushSync(() => {
    start(createRoot($("root")));
  });
  // 店の版では、まだ売価を変えられず、値札の絞り込みも出ない。印と絞り込みは、画面を通さずに付ける
  for (const i of items) saveItem(i, { tagWait: true });
  $("ntag").value = "yet";
  $("ntag").dispatchEvent(new Event("change"));
  const was = rows();
  expect(was).toHaveLength(200);
  expect(cur()).toEqual([was[0]]);
  expect(was[1].textContent).toContain("値札がまだ");
  const same = () => rows().every((r, k) => r === was[k]);

  vi.useFakeTimers({ toFake: ["Date"] });
  $("ggo").click();
  vi.setSystemTime(Date.now() + 500); // 窓を出した直後の押しは捨てる
  $("cgo").click();
  vi.useRealTimers();
  expect(head()).toBe("201商品の値札を替えました");
  expect(was[1].textContent).not.toContain("値札がまだ");
  expect(cur()).toEqual([]);
  expect(same()).toBe(true);

  was[1].querySelector("button")?.click();
  expect(head()).toBe(name(1));
  expect(cur()).toEqual([was[1]]);
  expect(same()).toBe(true);
});
