// 全部の画面と窓を、大きい値で開いて回り、欠ける・重なる・はみ出す所を並べる 1 つの HTML を書き出す。
// 使い方: node src/ui/check/build.mjs <アプリ.html> の後に、node src/ui/check/overflow.mjs <アプリ.html> <出力.html>。
// 出力を Windows の Chrome で開き、前に出したまま待つと、数分で DONE と結果が出る。CI では流さない。
// 1 つの大きさだけを測るときは、番地の終わりに #960x600-280（窓の幅x高さ-右の枠）を付ける。
// 人が居ないときは --headless=new --virtual-time-budget=36000000 --window-size=2000,1200 --dump-dom を付ける。結果だけが DOM に残る。
// ponytail: 見ない形は 3 つ。直書きの display: none で隠した所（出ていると数える）、字の上下の欠け、選ぶ欄（select）の字の欠け。画面に出たら足す
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { embed } from "./fonts.ts";
import { enlarge, nameOf, SIZES, screenOf, shown, tour } from "./tour.mjs"; // 出力の page では、tour.mjs の本文がそのまま入る

/* global document, NodeFilter, window -- measure から main までは、出力の page の中で動く */
const TEXT = { l: "大きい", m: "ふつう", s: "小さい" };
/** 確認の窓の題（D-207 の 7 つの操作）。1 つでも測れなければ ERROR */
const WINS =
  "この内容で在庫に入れますか｜この内容で登録しますか｜この内容で取り込みますか｜この売価に変えますか｜この値札を、全部替えましたか｜レジの売価を、アプリに合わせますか｜この商品を、在庫なしにしますか".split(
    "｜",
  );
/** 決めた後の結果の表（D-215）。測った升が無いか、右の枠の表で、幅 280 で 5 桁の額の升を測っていなければ ERROR */
const RESULTS = {
  まとめて登録の結果: "#kdone",
  値札の結果: "#gpane .res.tall",
  レジ合わせの結果: "#lpane .res.tall",
};

/** 測った面の中に、この字の部品がこの数だけ在ること。[名, 部品, 字, 数]。無ければ ERROR */
const MUST = [
  ["押せる行が 3 つの右の枠", "#gpane .rowb", ".", 3],
  ["最近の動きの、1 桁の行", "#gpane .mv2 dd", "^−\\d$", 1],
  ["最近の動きの、4 桁の行", "#gpane .mv2 dd", "^−\\d{4}$", 1],
  ["最近の動きの、cm までの m の行", "#gpane .mv2 dd", "^1998\\.75m（−1998\\.75m）$", 1],
  ["ダイアログの、長い商品の名", "#arows > :first-child dd", "^.{17,}$", 1],
  ["ダイアログの、cm までの m の記録", "#arows .all .nw", "^1998\\.75m（−1998\\.75m）$", 1],
  ["ダイアログの、範囲の在庫", "#arows .aft", "\\d〜\\d", 1],
  ["ダイアログの、5 桁の売価", "#arows .aft", "\\d{5}円$", 1],
  ["商品の一覧の黄色の印", "#list .mk", ".", 1],
  ["カレンダーの黄色の印", "#cal .mk", ".", 1],
  ["履歴の、年つきの日", "#wlist td", "^\\d{4}年", 1],
  ["履歴の、m の商品の数", "#wlist td", "\\d{4}\\.\\d\\d$", 1],
  ["履歴で取り消した後の面", "#wpane h2", "取り消しました$", 1],
  [
    "履歴で取り消した後の、番号が 3 つ在る面",
    "#wpane",
    "取り消しました.*JAN\\d{13}店内コード\\d{13}品番",
    1,
  ],
  ["同じ名の商品が在る、下の帯の文", "#gwill", "（店内コード \\d{13}）の記録を取り消しました", 1],
  ["履歴の直し方の文", "#wpane p", "入力してください。$", 1],
];

/** 進み具合に出す、面の数の見込み（2026-12-27 に測った数）。結果には使わない */
const FACES = 542;

/** 今の画面を 1 度測る。足りない物だけを found(重さ, 部品, 何が, px) へ渡し、字を測った升を返す。yield は、画面に順番を返してよい所 */
function* measure(w, fields, found) {
  const d = w.document;
  const root = [...d.querySelectorAll("dialog")].find((x) => x.open) ?? d.body;
  const styles = new Map();
  const style = (e) => styles.get(e) ?? styles.set(e, w.getComputedStyle(e)).get(e);
  // 隠れた画面と、読み上げにだけ出す字（.vh）の中へは下りない。ほかの画面も、隠れたまま全部 DOM に在る
  const [parts, texts] = [[], []];
  const walker = d.createTreeWalker(root, 5, (n) =>
    n.nodeType === 1 &&
    n.matches("[hidden], dialog:not([open]), .vh, script, style, option, datalist")
      ? NodeFilter.FILTER_REJECT
      : NodeFilter.FILTER_ACCEPT,
  );
  while (walker.nextNode()) {
    const n = walker.currentNode;
    if (n.nodeType === 1) parts.push(n);
    else if (n.data.trim()) texts.push(n);
  }
  yield;
  // 1. 打つ欄。どの欄にも値を入れてから、まとめて測る。1 つずつ入れて測ると、そのたびに全部を並べ直す
  const tries = [];
  for (const e of parts) {
    if (!e.matches("input") || e.type === "date") continue;
    const kind = fields[nameOf(e)];
    if (!kind) {
      found("種類が分からない", nameOf(e), "kinds.json に無い欄", 0);
      continue;
    }
    if (kind.探す) {
      // 番号も入れる探す欄は、13 桁の全部が見えること（D-252 の 6）
      if (kind.番号) tries.push({ e, was: e.value, all: [["誤り", "2900000000017"]] });
      continue;
    }
    const number = /^[\d.]+$/.test(kind.入れる);
    const level = number
      ? "誤り"
      : style(e).textOverflow === "ellipsis"
        ? ""
        : "名が「…」なしで切れる";
    const all = (kind.測る ?? [kind.入れる]).map((v) => [level, v]);
    if (number && kind.上限) all.push(["受ける上限の値だと欠ける", kind.上限]);
    tries.push({ e, was: e.value, all: all.filter(([x]) => x) });
  }
  for (let k = 0; tries.some((x) => x.all[k]); k++) {
    const now = tries.filter((x) => x.all[k]);
    for (const { e, all } of now) e.value = all[k][1];
    for (const { e, all } of now) {
      const px = e.scrollWidth - e.clientWidth;
      if (px > 0.5) found(all[k][0], nameOf(e), `「${all[k][1]}」が欄に入らない`, px);
    }
    yield;
  }
  for (const { e, was } of tries) e.value = was;
  // 2. 文字。scroll で隠れた分を除いて、見えている所だけを比べる
  const clips = new Map([[null, [-1e6, -1e6, 1e6, 1e6]]]);
  const clip = (e) => {
    if (clips.has(e)) return clips.get(e);
    let c = clip(e === root ? null : e.parentElement);
    if (style(e).overflow !== "visible") {
      const r = e.getBoundingClientRect();
      c = [
        Math.max(c[0], r.left),
        Math.max(c[1], r.top),
        Math.min(c[2], r.right),
        Math.min(c[3], r.bottom),
      ];
    }
    clips.set(e, c);
    return c;
  };
  const column = (cell) => {
    const heads = [...(cell.closest("table").querySelectorAll("thead th") ?? [])];
    const at = heads[heads.length - (cell.parentElement.children.length - cell.cellIndex)];
    return `${nameOf(cell.closest("tbody, thead, table")).replace(/ .*/, "")} の列「${at?.textContent ?? ""}」`;
  };
  const label = (e) => {
    const cell = e.closest("td, th");
    return cell?.closest("tbody") ? column(cell) : nameOf(e);
  };
  const pen = d.createElement("canvas").getContext("2d");
  const inks = new Map();
  /** 書体の上下の幅でなく、字の大きさの分の上と下。行の高さが 1 の大きい数は、書体の幅だと、すぐ上の字に掛かって見える */
  const ink = (e, { left, right, top }) => {
    const { fontWeight, fontSize, fontFamily } = style(e);
    const zoom = e.currentCSSZoom ?? 1; // 文字の大きさを替えた分。canvas は知らない
    const key = [zoom, fontWeight, fontSize, fontFamily].join();
    if (!inks.has(key)) {
      pen.font = `${fontWeight} ${fontSize} ${fontFamily}`;
      const m = pen.measureText("国");
      const base = Math.round(m.fontBoundingBoxAscent * zoom);
      const ends = [-m.actualBoundingBoxAscent, m.actualBoundingBoxDescent];
      inks.set(
        key,
        ends.map((v) => base + v * zoom),
      );
    }
    const [from, to] = inks.get(key);
    return { left, right, top: top + from, bottom: top + to };
  };
  const seen = [];
  const cells = new Set();
  const add = (e, r, text, box) => {
    const c = clip(box);
    const v = [
      Math.max(r.left, c[0]),
      Math.max(r.top, c[1]),
      Math.min(r.right, c[2]),
      Math.min(r.bottom, c[3]),
    ];
    if (v[2] - v[0] > 1 && v[3] - v[1] > 1) seen.push({ e, v, text });
  };
  const range = d.createRange();
  for (const t of texts) {
    yield;
    if (!t.isConnected) continue; // 順番を返した間に、描き直された
    const e = t.parentElement;
    const text = t.data.trim();
    range.selectNodeContents(t);
    const rects = [...(range.getClientRects?.() ?? [])];
    if (!rects.length) continue;
    if (e.closest("td")) cells.add(e.closest("td"));
    let box = e;
    while (box !== root && style(box).display === "inline") box = box.parentElement;
    const b = box.getBoundingClientRect();
    const number = /円|^[〜＋−-]?[\d,.]+[^\d]{0,2}$/.test(text);
    const cut = style(box).textOverflow === "ellipsis" && !number;
    const px = Math.max(...rects.map((r) => Math.max(r.right - b.right, b.left - r.left)));
    if (!cut && px > 0.5)
      found(
        number ? "誤り" : "名が箱からはみ出す",
        label(box),
        `「${text.slice(0, 14)}」が箱からはみ出す`,
        px,
      );
    for (const r of rects) add(e, ink(e, r), text.slice(0, 14), e); // 自分の箱で切ってある字も、出ない
  }
  for (const e of parts)
    if (e.matches("input, select, button") && e.getClientRects().length) {
      const { left, top, right, bottom } = e.getBoundingClientRect();
      // 探す欄の「×」と、名前の欄の「元の名前に戻す」を置く分は、右に空けてある
      const inner = e.nextElementSibling?.matches(".clr") || e.matches(".named input");
      const room = inner ? parseFloat(style(e).paddingRight) : 0;
      add(e, { left, top, right: right - room, bottom }, "", e.parentElement);
    }
  seen.sort((a, b) => a.v[1] - b.v[1]);
  for (const [k, a] of seen.entries()) {
    yield;
    for (let n = k + 1; n < seen.length && seen[n].v[1] < a.v[3]; n++) {
      const b = seen[n];
      const [x, y] = [0, 1].map((z) => Math.min(a.v[z + 2], b.v[z + 2]) - Math.max(a.v[z], b.v[z]));
      const low = Math.min(a.v[3] - a.v[1], b.v[3] - b.v[1]);
      if (
        x <= 0.5 ||
        y <= low / 2 ||
        !a.e.isConnected ||
        !b.e.isConnected ||
        a.e.contains(b.e) ||
        b.e.contains(a.e) ||
        !!a.e.closest("thead") !== !!b.e.closest("thead")
      )
        continue;
      found(
        "誤り",
        label(a.e),
        `「${a.text || nameOf(a.e)}」と「${b.text || nameOf(b.e)}」が重なる`,
        x,
      );
    }
  }
  // 3. 横の scroll と、窓の外に出たボタン・合計。窓の一覧の中のボタンは、scroll すれば出る
  const inList = (e) => {
    for (let p = e.parentElement; p !== root; p = p.parentElement)
      if (/auto|scroll/.test(style(p).overflowY)) return true;
    return false;
  };
  const page = d.documentElement;
  const wide = page.scrollWidth - page.clientWidth;
  if (wide > 0.5) found("誤り", "画面", "画面に横の scroll が出る", wide);
  for (const e of parts) {
    yield;
    if (e.scrollWidth > e.clientWidth && /auto|scroll/.test(style(e).overflowX))
      found("一覧に横の scroll", nameOf(e), "中が横に動く", e.scrollWidth - e.clientWidth);
    if (!e.matches("footer *, dialog button, dialog #csum *") || !e.getClientRects().length)
      continue;
    if (e.matches("dialog button") && inList(e)) continue;
    const r = e.getBoundingClientRect();
    const px = Math.max(r.right - w.innerWidth, r.bottom - w.innerHeight, -r.left, -r.top);
    if (px > 0.5) found("誤り", nameOf(e), "窓の外に出る", px);
  }
  // 4. 途中で折れる言葉（UI-HIST-D7）と、字の上と下の空きが違う黄色の印（D-251 の 5）
  for (const e of parts) {
    yield;
    const word = e.matches(
      ".mv h3, .mv2 dt span, .slim:not(.mv2) div:has(.act) :is(dt, .rowb > span), .mv2 .nw, #arows :is(dt, .nw, .aft)",
    );
    // 「小さい」は 0.9 倍なので、browser が丸めて 47.99px になる
    if (e.matches("#adlg button") && !(Math.abs(parseFloat(style(e).height) - 48) <= 0.5))
      found("誤り", nameOf(e), `ダイアログのボタンの高さが ${style(e).height}`, 48);
    if ((!word && !e.matches(".mk")) || !e.isConnected || !e.getClientRects().length) continue;
    range.selectNodeContents(e);
    const lines = [...range.getClientRects()];
    const [first, last] = [lines[0], lines.at(-1)];
    const text = e.textContent.trim();
    if (word) {
      if (last.top - first.top > 1)
        found("誤り", label(e), `「${text}」が途中で折れる`, last.top - first.top);
      continue;
    }
    const s = style(e);
    pen.font = `${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
    const m = pen.measureText(text);
    const zoom = e.currentCSSZoom ?? 1;
    const box = e.getBoundingClientRect();
    // browser は、書体の上の幅を px に丸めて、字の座る線を決める
    const base = Math.round(m.fontBoundingBoxAscent * zoom);
    const up = first.top + base - m.actualBoundingBoxAscent * zoom - box.top;
    const down = box.bottom - last.top - base - m.actualBoundingBoxDescent * zoom;
    if (Math.abs(up - down) > 1)
      found(
        "誤り",
        label(e),
        `「${text}」の印の空きが、上 ${up.toFixed(1)}・下 ${down.toFixed(1)}`,
        Math.abs(up - down),
      );
  }
  return [...cells];
}
/** わざと欠けさせた物と、欠けていない物を置き、見分けられるかを見る。字の幅も、この PC の字で測る */
function selfCheck(win) {
  const d = win.document;
  const box = d.createElement("dialog");
  box.style.cssText = `position:absolute;left:0;top:0;margin:0;overflow:visible;font:24px ${win.getComputedStyle(d.body).fontFamily}`;
  const at = (left, top, more = "") =>
    `style="font:inherit;position:absolute;left:${left}px;top:${top}px;${more}"`;
  const cut = "width:60px;white-space:nowrap";
  const search = (id, top, room) =>
    `<span ${at(0, top)}><input id="${id}" ${at(0, 0, `box-sizing:border-box;width:200px;padding:0 ${room}px 0 0`)}><button class="clr" ${at(170, 0, "width:30px;padding:0")}>×</button></span>`;
  const named = (id, top, room) =>
    `<div class="named" ${at(0, top)}><label><input id="${id}" ${at(0, 0, `box-sizing:border-box;width:200px;height:46px;padding:0 ${room}px 0 0`)}></label><button id="${id}b" ${at(158, 4, "width:38px;height:38px;margin:0;padding:0")}></button></div>`;
  /** 小さい見出しと、行の高さが 1 の大きい数 */
  const tall = (left, top) =>
    `<p ${at(left, 500, "margin:0;white-space:nowrap;font-size:16px;line-height:1.5")}>見出し${left}</p><p ${at(left, top, "margin:0;font-size:76px;line-height:1")}>9998</p>`;
  box.innerHTML = `<input id="narrow" ${at(0, 0, "width:60px")}><input id="wide" ${at(100, 0, "width:200px")}>
<span id="on1" ${at(400, 0)}>12345</span><span id="on2" ${at(420, 0)}>678</span><span id="off" ${at(600, 0)}>9</span>
${search("room", 50, 40)}${search("tight", 100, 0)}${search("short", 650, 60)}${named("half", 250, 48)}${named("half0", 310, 0)}
<span id="dots" ${at(400, 50, `${cut};overflow:hidden;text-overflow:ellipsis`)}>見本の長い名</span><span ${at(462, 50, "white-space:nowrap")}>右1</span>
<span id="long" ${at(400, 100, cut)}>見本の長い名</span><span ${at(462, 100, "white-space:nowrap")}>右2</span>
<span id="yen" ${at(600, 100, cut)}>99,999円</span><span class="vh" id="aloud" ${at(800, 100, "width:1px;height:1px;overflow:hidden;white-space:nowrap")}>99,999円</span>
<div id="adlg"><button id="h476" ${at(400, 180, "height:47.6px")}>高い</button><button id="h40" ${at(500, 180, "height:40px")}>低い</button></div>
<div id="list" ${at(0, 150, "width:60px;height:60px;overflow:auto")}><div style="width:900px;height:9000px"></div><button id="inlist">中</button></div>
<div class="mv"><h3 id="fold" ${at(0, 400, "margin:0;width:60px")}>最近の動き</h3><h3 id="flat" ${at(200, 400, "margin:0;width:60px;white-space:nowrap")}>最近の動き</h3></div>
<span class="mk" id="thick" ${at(400, 400, "font-size:18px;padding:0")}>値札がまだ</span><span class="mk" id="even" ${at(600, 400, "font-size:18px;line-height:1.17;padding:0 6px .075em")}>値札がまだ</span>
${tall(0, 526)}${tall(300, 500)}
<button id="out" ${at(0, 9000)}>外</button><footer><b id="foot" ${at(9000, 0)}>外</b></footer>`;
  d.body.append(box);
  box.show();
  const got = [];
  const five = { 入れる: "99998", 上限: "999998" };
  const find = { 探す: true };
  const all = measure(
    win,
    {
      "#narrow": five,
      "#wide": five,
      "#room": find,
      "#tight": { ...find, 番号: true },
      "#short": { ...find, 番号: true },
    },
    (...found) => got.push(found.join(" ")),
  );
  while (!all.next().done);
  const pen = d.createElement("canvas").getContext("2d");
  // アプリの並びのまま測る。書体が読めないか、名を間違えていれば、控えの BIZ UDPゴシックの 76 が出る
  const digits = [400, 700].map((weight) => {
    pen.font = `${weight} 100px ${win.getComputedStyle(d.body).fontFamily}`;
    return pen.measureText("0").width;
  });
  box.remove();
  /** 1 つの検査は [題, 合うか, 当たる見本の字か名]。不合格なら、その見本で見つけた物を全部出す */
  const has = (...words) => got.some((g) => words.every((x) => g.includes(x)));
  return [
    [
      "狭い欄だけを、ふつうの値でも上限の値でも見つける",
      has("誤り #narrow") && has("受ける上限の値だと欠ける #narrow") && !has("#wide"),
      /#(narrow|wide)/,
    ],
    ["重なる字だけを見つける", has("12345", "678", "重なる") && !has("「9」"), /「(12345|678|9)」/],
    [
      "大きい数に本当に掛かる見出しだけを見つける",
      has("見出し300", "重なる") && !has("見出し0", "重なる"),
      /見出し|9998/,
    ],
    [
      "「×」が字に掛かる探す欄だけを見つける",
      has("#tight", "×", "重なる") && !has("#room"),
      /#(tight|room)|×/,
    ],
    [
      "13 桁の番号が入らない探す欄だけを見つける",
      has("誤り #short", "欄に入らない") && !has("#tight", "欄に入らない"),
      /#(tight|short)/,
    ],
    [
      "「元の名前に戻す」が字に掛かる名前の欄だけを見つける",
      has("#half0", "重なる") && !got.some((g) => /#halfb?[ 」]/.test(g) && g.includes("重なる")),
      /#half/,
    ],
    [
      "隣に掛かる名だけを見つけ、「…」で切った名は数えない",
      has("右2", "重なる") && !has("右1"),
      /右[12]/,
    ],
    [
      "箱からはみ出す金額と名を見つけ、「…」で切った名と、読み上げにだけ出す字は数えない",
      has("誤り #yen", "箱からはみ出す") &&
        has("#long", "箱からはみ出す") &&
        !has("#dots", "箱からはみ出す") &&
        !has("#aloud"),
      /#(yen|long|dots|aloud)/,
    ],
    [
      "低いダイアログのボタンだけを見つけ、0.5px までの丸めは数えない",
      has("誤り #h40", "高さ") && !has("#h476", "高さ"),
      /#h4/,
    ],
    [
      "窓の外のボタンと、下の帯の字だけを見つけ、一覧の中は数えない",
      has("#out ") && has("#foot ") && !has("#inlist"),
      /#(out|foot|inlist)/,
    ],
    [
      "途中で折れた見出しだけを見つける",
      has("#fold", "途中で折れる") && !has("#flat", "折れる"),
      /#(fold|flat)/,
    ],
    [
      "字の上と下の空きが違う印だけを見つける",
      has("#thick", "印の空き") && !has("#even", "印の空き"),
      /#(thick|even)/,
    ],
    [
      "画面と一覧の、横の scroll を見つける",
      has("誤り 画面 ") && has("一覧に横の scroll #list"),
      /scroll/,
    ],
    [
      `字は同梱の Noto Sans JP（数字の幅は、ふつう ${digits[0]}、太字 ${digits[1]}。57 と 59 のはず）`,
      Math.abs(digits[0] - 57) < 0.5 && Math.abs(digits[1] - 59) < 0.5,
    ],
  ].map(([t, ok, about]) => {
    if (ok) return `自己検査 合格: ${t}`;
    const near = about ? got.filter((g) => about.test(g)) : [];
    return `自己検査 不合格: ${t}〔見つけた物: ${near.join("｜") || "無し"}〕`;
  });
}
/** 境目を矢印で動かし、右の枠を want まで広げる。文字の大きさを替えた後の形も、ここで合う */
function setPane(w, want) {
  w.dispatchEvent(new w.Event("resize"));
  const grip = w.document.getElementById("grip");
  if (!grip && !w.document.querySelector("main:not([hidden]) > .pane")) return; // 開けない画面には、右の枠が無い
  const is = (name) => Number(grip?.getAttribute(`aria-value${name}`));
  const fits = () => is("now") === Math.min(want, is("max"));
  if (fits()) return; // 1 つ押すたびに、全部を並べ直す
  const press = (key, n) => {
    for (let k = 0; k < n; k++)
      grip?.dispatchEvent(new w.KeyboardEvent("keydown", { key, bubbles: true }));
  };
  for (let k = 0; k < 13 && is("now") > 280; k++) press("ArrowRight", 1);
  press("ArrowLeft", Math.ceil((want - 280) / 16));
  if (!fits()) window.failed ??= `右の枠の幅が ${want} にならない`;
}
/** 全部を回る。open は場面を開き、resize は窓の大きさを替える。keep は、焦点が外れた道をやり直す */
async function run(open, resize, fields, tell, rest, keep) {
  const all = new Map();
  const built = new Set(); // アプリに在る画面と窓
  const screens = new Set();
  const done = new Set();
  const quick = new Set();
  const wins = new Set();
  const results = new Set();
  const must = new Set();
  let n = 0;
  const visit = async (w, where) => {
    const d = w.document;
    const at = screenOf(d);
    for (const e of d.querySelectorAll("main[id], dialog[id]")) built.add(e.id);
    const css = "input, select, button, .pane h2, dialog h2, dialog thead th"; // 窓は、題と列で見分ける
    const names = [...at.querySelectorAll(css)].filter(shown);
    /** 知らせは、字でも見分ける */
    const told = () =>
      [...at.querySelectorAll("p, .ng"), ...d.querySelectorAll("#lost > *")]
        .filter(shown)
        .map((e) => e.textContent.replace(/\d/g, "9"))
        .concat(at.querySelectorAll(".rowb").length) // 押せる行の数でも見分ける
        .concat([...at.querySelectorAll("#arows dt, #arows .aft")].map((e) => e.textContent.length))
        .join();
    const said = told();
    const key = [
      where,
      ...new Set(names.map((e) => (/^(H2|TH)$/.test(e.tagName) ? e.textContent : nameOf(e)))),
      said,
    ].join();
    rest.late(); // 焦点が外れていれば、ここで抜ける
    if (done.has(key)) return;
    const was = d.body.dataset.size;
    const found = []; // 測り終わるまで、結果に入れない
    const tables = new Set();
    const met = MUST.filter(
      ([, css, text, n]) =>
        [...at.querySelectorAll(css)].filter(
          (e) => shown(e) && new RegExp(text).test(e.textContent),
        ).length >= n,
    );
    for (const [wide, high, pane] of SIZES) {
      await resize(w, wide, high);
      for (const [size, name] of Object.entries(TEXT)) {
        d.body.dataset.size = size;
        setPane(w, pane);
        const on = `${wide}x${high}（枠 ${pane}）${name}`;
        const steps = measure(w, fields, (...x) => found.push([on, ...x]));
        let step = steps.next();
        for (; !step.done; step = steps.next()) {
          if (quick.has(key) || !rest.late()) continue;
          await rest.turn();
          if (screenOf(d) === at && told() === said) continue;
          // 「読んでいます。」のように、順番を返すと変わる面。初めから歩き直し、次は止めずに測る
          quick.add(key);
          throw Object.assign(new Error("測る途中で面が変わった"), { again: true });
        }
        const cells = step.value;
        const narrow = pane === 280 || SIZES.every((x) => x[2] > 280);
        for (const [t, css] of Object.entries(RESULTS))
          if (
            cells.some(
              (e) =>
                e.closest(css) &&
                (css === "#kdone" || (narrow && /^\d\d,\d{3}円$/.test(e.textContent.trim()))),
            )
          )
            tables.add(t);
      }
    }
    d.body.dataset.size = was;
    rest.late();
    done.add(key);
    screens.add(at.id);
    for (const t of tables) results.add(t);
    for (const [t] of met) must.add(t);
    for (const [on, level, part, what, px] of found) {
      const k = `${level}\t${where} ${part}\t${what.replace(/「[^」]*」が箱/, "文字が箱").replace(/「.*」が重なる/, "文字が重なる")}`;
      const x = all.get(k) ?? { px: -1, on: new Set() };
      all.set(k, x);
      if (px > x.px) Object.assign(x, { px, what });
      x.on.add(on);
    }
    if (where === "cdlg") wins.add(names.find((e) => e.tagName === "H2").textContent);
    tell(++n);
  };
  const valueOf = (e) => fields[nameOf(e)]?.入れる;
  await tour(open, valueOf, visit, { keep });
  done.clear();
  await tour(open, valueOf, visit, { goods: 300, limit: 2, paths: false, keep });
  const order = [
    "誤り",
    "種類が分からない",
    "受ける上限の値だと欠ける",
    "一覧に横の scroll",
    "名が「…」なしで切れる",
    "名が箱からはみ出す",
  ];
  const total = SIZES.length * Object.keys(TEXT).length;
  const lines = order.flatMap((level) => {
    const v = [...all]
      .filter(([k]) => k.startsWith(`${level}\t`))
      .sort((a, b) => b[1].px - a[1].px);
    return [
      `== ${level} ${v.length}`,
      ...v.map(
        ([k, x]) =>
          `${k.split("\t")[1]}: ${x.what}、${Math.ceil(x.px)}px 足りない〔${x.on.size === total ? "どの大きさでも" : [...x.on].join("、")}〕`,
      ),
    ];
  });
  const out = [
    `確かめた窓 ${wins.size}: 「${[...wins].join("」「")}」`,
    `確かめた結果 ${results.size}: 「${[...results].join("」「")}」`,
    `画面と窓 ${screens.size}（${[...screens].join(" ")}）、測った面 ${n}`,
    ...lines,
  ];
  return {
    out,
    lost: [
      ...WINS.filter((t) => !wins.has(t)),
      ...Object.keys(RESULTS).filter((t) => !results.has(t)),
      ...MUST.map(([t]) => t).filter((t) => !must.has(t)),
      ...[...built].filter((id) => !screens.has(id)),
    ],
  };
}
/** page と、その中の画面の両方で、画面の script より先に動く。例外を page の failed に、焦点が外れたことを away に残す。
 *  page と画面の間で焦点が移っただけなら、page の hasFocus() は true のまま */
function watch() {
  const top = window.parent;
  window.print = () => {}; // 印刷の窓が開くと、焦点が外れる
  window.addEventListener(
    "error",
    (e) => (top.failed ??= `画面の中で例外 ${e.error?.stack ?? e.message}`),
  );
  window.addEventListener("blur", () => {
    if (!top.document.hasFocus()) top.away = true;
  });
}
/** 書体を先に読む。使う字が出てから読むので、待たずに測ると、控えの書体の幅になる */
async function readFonts(d) {
  for (const weight of [400, 700])
    await d.fonts?.load(`${weight} 24px "Bundled Noto Sans JP"`, "0").catch(() => {});
}
/** page の中で動く */
async function main(html, fields, made) {
  const [log, frame0] = [document.createElement("pre"), document.createElement("p")];
  document.body.append(log, frame0);
  const say = (v) => (log.textContent = [made, ...v].join("\n"));
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  let frame;
  const big = new Map(); // 場面 → 大きくした画面
  const open = async (scene) => {
    window.focus(); // 焦点の在る画面を消すと、page からも焦点が外れる
    frame?.remove();
    window.sessionStorage.clear(); // 場面どうしが共用する。前の場面で戻した結果が残ると、次の場面がそこから始まる
    frame = document.createElement("iframe");
    Object.assign(frame.style, { width: "1366px", height: "768px", border: 0 });
    if (!big.has(scene)) big.set(scene, enlarge(html, scene));
    frame.srcdoc = big.get(scene);
    const loaded = new Promise((ok) => (frame.onload = ok));
    document.body.append(frame);
    await loaded;
    await readFonts(frame.contentDocument);
    return frame.contentWindow;
  };
  const resize = async (w, wide, high) => {
    Object.assign(frame.style, { width: `${wide}px`, height: `${high}px` });
    const off = () => Math.abs(w.innerWidth - wide) > 1 || Math.abs(w.innerHeight - high) > 1;
    for (let k = 0; k < 50 && off(); k++) await wait(20);
    if (off()) window.failed ??= `窓の大きさが ${wide}x${high} にならない`;
  };
  const only = window.location.hash.slice(1);
  if (only) {
    const at = SIZES.filter(([wide, high, pane]) => only === `${wide}x${high}-${pane}`);
    if (!at.length) return say([`ERROR 番地の終わりの大きさ「${only}」が無い`]);
    SIZES.splice(0, SIZES.length, ...at);
    made += `、${only} だけ`;
  }
  await readFonts(document); // 読めなければ、自己検査の字の幅が合わず、不合格と出る
  const check = selfCheck(window);
  /** 焦点が無いと、browser は focus の event を起こさず、欄を選ばないまま打った形になる */
  const focused = async (why) => {
    if (!document.hasFocus()) say([...check, why]);
    while (!document.hasFocus()) await wait(200);
  };
  await focused("この page の中を 1 度押すと、測り始める");
  watch();
  if (check.some((t) => t.startsWith("自己検査 不合格"))) window.failed ??= "自己検査が不合格";
  const start = Date.now();
  let [turn, redo, told] = [start, 0, ""];
  const tell = (n) => {
    told = `測っています。${n} / ${n > FACES ? n : FACES} 面`;
    say([...check, told]);
  };
  tell(0);
  /** 40 ミリ秒を超えて続けていれば、画面に順番を返す。続けすぎると「応答なし」になる */
  const rest = {
    late() {
      if (window.away) throw new Error("焦点が外れた");
      return Date.now() - turn >= 40;
    },
    async turn() {
      await wait(0);
      turn = Date.now();
    },
  };
  /** 1 つの道を歩く。途中で焦点が外れたら、戻るのを待って初めから歩き直す。測り終えた面は飛ばすので、測り直すのは途中の面だけ */
  const keep = async (walk) => {
    for (;;) {
      const bad = await walk().then(
        () => undefined,
        (e) => e,
      );
      if (!window.away) {
        if (!bad) return;
        if (!bad.again) throw bad;
        continue;
      }
      if (++redo > 50) throw new Error("焦点が 50 回外れた");
      await focused(`${told}で止まっています。この page を押してください。続きから測ります`);
      window.away = false;
      say([...check, told]);
    }
  };
  const end = (v) => {
    say(v);
    document.body.replaceChildren(log); // 結果だけを残す
  };
  try {
    const { out, lost } = await run(open, resize, fields, tell, rest, keep);
    if (lost.length) window.failed ??= `測れなかった画面と窓: ${lost.join("、")}`;
    end([
      window.failed ? `ERROR ${window.failed}` : "DONE",
      ...check,
      `${Math.round((Date.now() - start) / 1000)} 秒、焦点が外れて測り直した回数 ${redo}`,
      ...out,
    ]);
  } catch (e) {
    end([`ERROR ${window.failed ? `${window.failed}。その後、` : ""}${e.stack}`, ...check]);
  }
}

const kinds = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, "kinds.json"), "utf8")).欄;
const fields = Object.fromEntries(
  Object.entries(kinds).flatMap(([kind, { 入れる, 測る, 上限, 部品, 番号も入れる }]) =>
    部品.map((n) => [
      n,
      { 入れる, 測る, 上限, 探す: kind === "探す言葉", 番号: 番号も入れる?.includes(n) },
    ]),
  ),
);
const [from, to] = process.argv.slice(2);
const lib = fs
  .readFileSync(path.join(import.meta.dirname, "tour.mjs"), "utf8")
  .replace(/^export /gm, "");
const git = ["describe", "--always", "--dirty", "--exclude=*"]; // commit していない直しがあれば、-dirty が付く
const made = `版 ${execFileSync("git", git, { cwd: import.meta.dirname, encoding: "utf8" }).trim()}、${fs.statSync(from).mtime.toLocaleString("ja-JP")} に作った ${path.basename(from)}`;
const html = embed(fs.readFileSync(from, "utf8")).replace(
  "<head>",
  () => `<head><script>(${watch})()</script>`,
);
/** 自己検査が、アプリと同じ書体で測るように、書体の指定だけを写す */
const face = `${(html.match(/@font-face \{.*\}/g) ?? []).join("\n")}
body { ${/font: 18px.*;/.exec(html)?.[0]} }`;
const data = JSON.stringify([html, fields, made]).replaceAll("<", "\\u003c");
fs.writeFileSync(
  to,
  `<!doctype html><meta charset="utf-8"><title>欠けを測る ${made}</title><style>${face}</style><body>
<script>
${lib}
const FACES = ${FACES}, TEXT = ${JSON.stringify(TEXT)}, WINS = ${JSON.stringify(WINS)}, RESULTS = ${JSON.stringify(RESULTS)}, MUST = ${JSON.stringify(MUST)};
${[measure, selfCheck, setPane, run, watch, readFonts, main].join("\n")}
main(...${data});
</script>`,
);
