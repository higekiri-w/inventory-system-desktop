// 欄・選ぶ欄・ボタンを動かした画面から、覚える物（画面の file のいちばん外の変数と、state.ts の項目）を code から取り出し、
// kinds.json と照らす。足し忘れ・消し忘れがあれば落ちる。使い方: MARK=1 LINK=1 で build.mjs を流し、node parts.mjs <その出力.html>
import fs from "node:fs";
import path from "node:path";
import { Window } from "happy-dom";
import { read } from "./code.ts";
import { ALL, callsOf, enlarge, GROUP, nameOf, shown, tour, twice } from "./tour.mjs";

const page = fs.readFileSync(process.argv[2], "utf8");
const kinds = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, "kinds.json"), "utf8"));
const kindOf = new Map(); // 「分け 部品」→ 種類
for (const [group, list] of Object.entries(kinds))
  for (const [kind, v] of Object.entries(list))
    for (const name of v.部品 ?? v) kindOf.set(`${group} ${name}`, kind);
const found = new Map(); // 「分け 部品」→ 初めに出た所
const bad = new Set();
const note = (part, at) => found.has(part) || found.set(part, at);

// ---- 画面。確認の窓は、出てすぐの操作を受けないので、時計を、読むたびに 1 秒進める
let clock = Date.now();
Date.now = () => (clock += 1000);
let last;
async function open(scene) {
  await last?.happyDOM.close(); // 閉じないと、メモリに残り続ける
  const html = enlarge(page, scene);
  const script = /<script>([\s\S]*)<\/script>/.exec(html);
  // 画面の中の例外は、そのまま投げる
  const w = new Window({ url: "http://localhost/", settings: { errorCapture: "disabled" } });
  last = w;
  w.document.write(html.replace(script[0], ""));
  w.print = () => {};
  const later = w.setTimeout.bind(w); // 閉じた後に動かない
  new Function("window", "document", "setTimeout", script[1])(w, w.document, later);
  return w;
}
const seen = new Set();
// ボタンの地の色を決める CSS の選び方。乗せた時の色と、全部のボタンに当たる物は、形を決めないので除く。
// ponytail: happy-dom は `:is(.a, .b .c) button` を、.c の外でも当たると答える。その形で background を書くと見逃す
const css = /<style>([\s\S]*?)<\/style>/.exec(page)[1].replace(/\/\*[\s\S]*?\*\//g, "");
const shapes = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .filter(([, , body]) => /(?<![\w-])background(-color)?:/.test(body))
  .flatMap(([, all]) => all.match(/(?:\((?:[^()]|\([^()]*\))*\)|[^,()])+/g))
  .map((x) => x.trim())
  .filter((x) => !/:hover|::|^(button|\*)$/.test(x));
/** 新しい物を作り始めるボタン */
const ADD =
  /^#(bnewbox|bnew|more|vadd|ksame|kmore)$|\[data-act=(toreg|rnew|rnext|ragain|cadd)\]$|\[data-(new|treg)\]$/;
const valueOf = (e) => kinds.欄[kindOf.get(`欄 ${nameOf(e)}`)]?.入れる;
const visit = ({ document: d }, at) => {
  for (const e of d.querySelectorAll("[data-go]"))
    if (d.getElementById(e.dataset.go)?.tagName !== "MAIN") {
      console.error(
        `画面 ${e.closest("main, dialog")?.id ?? at} の「${e.textContent.trim()}」が開く ${e.dataset.go} は、無い画面`,
      );
      process.exit(1); // 押すと例外で止まるので、先に言う
    }
  for (const row of d.querySelectorAll("tr")) {
    const two = twice(row);
    if (two)
      bad.add(
        `1 つの行に「${two}」が 2 つ在る。欄は data-*、ボタンは data-act を付けて、名を分ける`,
      );
  }
  for (const x of callsOf(d.getElementById("root"))) seen.add(x);
  for (const e of d.querySelectorAll(ALL)) {
    if (!shown(e)) continue;
    seen.add(e.dataset.src);
    const name = nameOf(e);
    // 押す字の決まり（D-220）。消す・やめるは .drop だけ、足すは青い塗りだけ
    const word = e.tagName === "BUTTON" ? e.textContent.trim() : "";
    const quits =
      /(やめる|消す|取り消す|外す|空にする|保存しない|保存しないで移る|残さずに戻す)$/.test(word);
    if (quits !== e.matches(".drop"))
      bad.add(`${name}「${word}」は、.drop を${quits ? "付ける" : "外す"}`);
    if (ADD.test(name) !== /^＋ ./.test(word))
      bad.add(`${name}「${word}」は、「＋ 」を${ADD.test(name) ? "付ける" : "外すか、ADD に足す"}`);
    if (ADD.test(name) && !e.matches(".go, .main")) bad.add(`${name}「${word}」は、青い塗りにする`);
    if (e.tagName === "BUTTON" && !shapes.some((x) => e.matches(x)))
      bad.add(`${name}「${word}」に、形の決まりが 1 つも当たらない。class を直す`);
    const label = e.getAttribute("aria-label") ?? e.closest("label")?.textContent ?? "";
    note(
      `${GROUP[e.tagName]} ${name}`,
      `画面 ${at}（${(label || e.textContent).trim().slice(0, 20)}）`,
    );
  }
};
await tour(open, valueOf, visit, { goods: 1 }); // 表に貼る商品を減らすと、半分の時間で同じ物が出る

const code = read(path.join(import.meta.dirname, ".."));
for (const at of code.parts)
  if (!seen.has(at)) bad.add(`${at} は、回ったどの画面にも出ない。tour.mjs に押す道を足すか、消す`);
for (const name of code.kept) note(`覚える物 ${name}`, "code");

for (const [part, at] of found) {
  const group = part.split(" ")[0];
  if (!kindOf.has(part))
    bad.add(
      `${at} の「${part}」が kinds.json に無い。「${group}」の ${Object.keys(kinds[group]).join("・")} のどれかに足す`,
    );
}
for (const part of kindOf.keys())
  if (!found.has(part)) bad.add(`kinds.json の「${part}」は、もう画面にも code にも無い。消す`);
if (bad.size) {
  console.error([...bad].join("\n"));
  process.exit(1);
}
