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
/** 新しい物を作り始めるボタン */
const ADD =
  /^#(bnewbox|bnew|more|vadd|ksame|kmore)$|\[data-act=(toreg|rnew|rnext|ragain|cadd)\]$|\[data-(new|treg)\]$/;
// ---- 計算した見た目（D-252、D-220 の 2 の例外）。:hover は、いつも載せている物として読む分も見る
const looks = new Map(); // 見た所 → 見た物
const px = (v) => parseFloat(v) || 0;
const same = (at, what, got, want) => {
  looks.set(at, true);
  if (String(got) !== String(want)) bad.add(`${at}: ${what}が ${got}。${want} にする`);
};
const RED = "#b3261e";
/** 探す欄は 44px・18px・1px の灰色。横に並ぶボタンと選ぶ欄も 44px。1 つの部品は 1 度だけ見る */
function finders(d, style) {
  for (const name of kinds.欄.探す言葉.部品) {
    const e = [...d.querySelectorAll("input")].find((x) => shown(x) && nameOf(x) === name);
    if (!e || looks.has(`探す欄 ${name}`)) continue;
    const { height, fontSize, borderTopWidth, borderTopColor } = style(e);
    // 焦点の在る欄は、線が青い
    const line = e === d.activeElement && borderTopColor === "#0067c0" ? "#8a8a8a" : borderTopColor;
    const got = [height, fontSize, borderTopWidth, line];
    same(`探す欄 ${name}`, "高さ・字・線", got, ["44px", "18px", "1px", "#8a8a8a"]);
    for (const b of e.closest(".find, .pfind")?.querySelectorAll("select, button") ?? [])
      if (shown(b) && !b.matches(".clr, #nchips *"))
        same(
          `探す欄の横 ${nameOf(b)}`,
          "高さと字",
          [style(b).height, style(b).fontSize],
          ["44px", "18px"],
        );
  }
}
/** 確認の窓の見出し。まとまりの在る窓と、無い窓 */
function headings(d, style) {
  const parts = [...d.querySelectorAll("#crows .part td")];
  const at = `まとまりが${parts.length ? "在る" : "無い"}確認の窓`;
  const see = (e, what, ...want) => {
    const s = style(e);
    same(at, what, [s.fontSize, s.fontWeight, s.backgroundColor].slice(0, want.length), want);
  };
  const white = style(d.querySelector("#cdlg thead th")).backgroundColor;
  if (white !== "" && !/^(#fff|#ffffff|transparent|white|rgba\(0, 0, 0, 0\))$/.test(white))
    bad.add(`${at}: 列の見出しに帯（${white}）が在る`);
  see(d.querySelector("#cdlg thead th"), "列の見出し", "16px", "400");
  for (const e of parts) {
    see(e, "まとまりの見出し", "18px", "700", "#e9eff5");
    same(at, "前のまとまりとの空き", px(style(e).borderTopWidth) >= 10, true);
  }
  if (parts.length > 1) same(at, "2 つ目からの空き", style(parts[1]).borderTopWidth, "24px");
  const name = d.querySelector("#crows th");
  // happy-dom は、th を太くしない。太さを書いてあるのは、細くする時だけ
  see(name, "行の名", "18px");
  same(at, "行の名を細くする決まり", style(name).fontWeight === "400", parts.length > 0);
}
/** 小さいダイアログ。決めるボタンだけを塗る。ほかの「取り消す」は塗らない */
function small(d, style) {
  const [ago, astop] = [d.getElementById("ago"), d.getElementById("astop")];
  const fill = (e) => [style(e).backgroundColor, style(e).color, style(e).height];
  same("決めるボタン", "地・字・高さ", fill(ago), [RED, "#fff", "48px"]);
  same("「閉じる」", "高さ", style(astop).height, "48px");
  if (style(astop).backgroundColor === RED) bad.add("「閉じる」まで塗ってある");
}
/** e に当たる決まりのうち、いちばん強い物の prop の値。happy-dom は :not(#_) の強さを数えないので、ここで数える。:is の中は、1 つ目の候補で数える */
function winner(e, css, prop) {
  let best = [[-1], ""];
  for (const [, all, body] of css
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const value = new RegExp(`(?:^|;)\\s*${prop}:\\s*([^;]+)`).exec(body)?.[1].trim();
    if (!value || /^\s*@/.test(all)) continue;
    for (const one of all.split(/,(?![^(]*\))/)) {
      if (/::|:focus|:active/.test(one) || !e.matches(one.trim())) continue;
      const flat = one.replace(/:(?:is|not)\(([^(),]*)[^()]*\)/g, "$1");
      const power = [/#[\w-]+/g, /\.[\w-]+|\[[^\]]*\]|:[\w-]+/g, /(?:^|[\s>+~])[a-z]\w*/g].map(
        (re) => (flat.trim().match(re) ?? []).length,
      );
      const at = power.findIndex((n, k) => n !== (best[0][k] ?? 0));
      if (best[0][0] < 0 || at < 0 || power[at] > best[0][at]) best = [power, value];
    }
  }
  return best[1];
}
const styled = new Map(); // 題 → 1 度見た
function look(w, at) {
  const d = w.document;
  const was = d.querySelector("style").textContent;
  const style = (e) => w.getComputedStyle(e);
  finders(d, style);
  const head = d.querySelector("main:not([hidden]) .sheet thead th");
  if (head && !looks.has("画面の列の見出し")) {
    const { fontSize, fontWeight, backgroundColor } = style(head);
    same(
      "画面の列の見出し",
      "字・太さ・帯",
      [fontSize, fontWeight, backgroundColor],
      ["16px", "700", "#e9eff5"],
    );
  }
  const drop = [...d.querySelectorAll(".drop")].find((e) => shown(e) && e.id !== "ago");
  if (drop && style(drop).backgroundColor === RED) bad.add(`${nameOf(drop)} まで塗ってある`);
  const key = `${at} ${d.querySelectorAll("#crows .part").length}`;
  if (!/^(cdlg|adlg)/.test(at) || styled.has(key)) return;
  styled.set(key, true);
  if (at === "cdlg") headings(d, style);
  else {
    small(d, style);
    const ago = d.getElementById("ago");
    // 載せた時も塗りのまま。薄い赤に負けると、白い字が読めない
    for (const [when, text] of [
      ["ふだん", was.replace(/[^{}]*:hover[^{}]*\{[^{}]*\}/g, "")],
      ["載せた時", was.replaceAll(":hover", "")],
    ])
      same(
        `決めるボタン（${when}）`,
        "勝つ決まりの地と字",
        [winner(ago, text, "background(?:-color)?"), winner(ago, text, "color")],
        ["var(--red)", "var(--paper)"],
      );
  }
}
const valueOf = (e) => kinds.欄[kindOf.get(`欄 ${nameOf(e)}`)]?.入れる;
const visit = ({ document: d }, at) => {
  for (const e of d.querySelectorAll("[data-go]"))
    if (d.getElementById(e.dataset.go)?.tagName !== "MAIN") {
      console.error(
        `画面 ${e.closest("main, dialog")?.id ?? at} の「${e.textContent.trim()}」が開く ${e.dataset.go} は、無い画面`,
      );
      process.exit(1); // 押すと例外で止まるので、先に言う
    }
  look(d.defaultView, at);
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
for (const at of [
  ...kinds.欄.探す言葉.部品.map((x) => `探す欄 ${x}`),
  ...["在る", "無い"].map((x) => `まとまりが${x}確認の窓`),
  ...["#nopen", "#wkind", "#pdept", "#stime", "#vb"].map((x) => `探す欄の横 ${x}`),
  "画面の列の見出し",
  ...["決めるボタン", "決めるボタン（載せた時）"],
])
  if (!looks.has(at)) bad.add(`${at} の見た目を、見ていない`);
if (bad.size) {
  console.error([...bad].join("\n"));
  process.exit(1);
}
