// 欄に打つ数と、表の額・数・決まった言葉が、1 行で入るかを、CSS と字の幅から計算する（D-208）。描いて見るのは overflow.mjs
// 使い方: LINK=1 node src/ui/check/build.mjs <アプリ.html> の後に、node src/ui/check/widths.mjs <アプリ.html>。大きさと入れる値は、overflow.mjs と同じ物を使う
// ponytail: 計算しない物は 2 つ。結果の表以外の商品の名と、横に並べる flex の中の欄。欠けが出たら足す
import assert from "node:assert";
import fs from "node:fs";
import path from "node:path";
import { face } from "./fonts.ts";
import { open } from "./open.mjs";
import { enlarge, nameOf, SIZES, shown } from "./tour.mjs";
import { yes } from "./yes.mjs";

// 確認の窓は、出てすぐの操作を受けない。時計を、読むたびに 1 秒進める
let clock = Date.now();
Date.now = () => (clock += 1000);

const { 欄 } = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, "kinds.json"), "utf8"));
/** 数と番号を打つ欄の名 → 入れる値 */
const values = new Map(
  ["金額", "数", "知らせる数", "番号"].flatMap((k) =>
    欄[k].部品.map((name) => [name, 欄[k].測る ?? [欄[k].入れる]]),
  ),
);
const BAR = 15; // Windows の Chrome の、縦の scroll の幅
/** メニューを畳み、文字「小さい」で、一覧がちょうど 1100 を超える所。メーカーと番号の列が出て、ほかの列がいちばん狭い */
const SHUT = [1366, 768, 417, true];
const html = fs.readFileSync(process.argv[2], "utf8");
const css = /<style>([\s\S]*)<\/style>/.exec(html)[1];
/** 太い字の幅（em）。画面の書体は、file から読む。控えの BIZ UDPゴシックは、測った数。d は数字で、無い字は、いちばん広い 1 で数える */
const [MEDIUM, BOLD] = ["Medium", "Bold"].map((x) => face(`NotoSansJP-${x}.woff`));
const NOTO = BOLD.em;
const BIZ = { d: 0.76, 1: 0.63, ".": 0.33, ",": 0.33, "−": 0.84, m: 0.96 };
const biz = (c) => BIZ[c] ?? (/\d/.test(c) ? BIZ.d : 1);
/** どちらの書体でも入るように、広いほう */
const wide = (t) => Math.max(...[NOTO, biz].map((em) => sum([...t].map(em))));

const OPS = {
  "*": (a, b) => a * b,
  "/": (a, b) => a / b,
  "+": (a, b) => a + b,
  "-": (a, b) => a - b,
};
/** happy-dom が読まない @container・cqi・min() を、幅を 1 つに決めて先に解いた CSS */
function solve(css, { win, list, pane, z }) {
  const on = (w) => (_, q) => {
    const all = [...q.matchAll(/\((min|max)-width: ([\d.]+)px\)/g)];
    return `@media ${all.every(([, m, v]) => (m === "min" ? w >= +v : w <= +v)) ? "all" : "print"} {`;
  };
  let s = css
    .replace(/@media (\([^{]*width[^{]*)\{/g, on(win))
    .replace(/@container list (\([^{]*)\{/g, on(list))
    .replace(/@container pane (\([^{]*)\{/g, on(pane))
    .replaceAll("var(--k)", ".75") // 「大きい」は、大きい数字の見出しだけが違う
    .replaceAll("var(--z)", z)
    .replace(/display: table-(cell|column)/g, "display: block") // happy-dom が知らない値。捨てられて、隠れたままになる
    .replace(/([\d.]+)cqi/g, (_, v) => `${(v * pane) / 100}px`);
  for (let was; was !== s; ) {
    was = s;
    s = s.replace(/\b(calc|min|max)\(([\d., px*/+-]+)\)/g, (_, f, args) => {
      const all = args.split(",").map((x) => {
        const [first, ...rest] = x
          .replaceAll("px", "")
          .trim()
          .split(/ ([*/+-]) /);
        return rest.reduce((n, op, k) => (k % 2 ? n : OPS[op](n, +rest[k + 1])), +first);
      });
      return `${f === "min" ? Math.min(...all) : Math.max(...all)}px`;
    });
  }
  return s;
}

/** 商品の一覧の「状態」に、店の版で出る言葉の全部（goods.tsx の Row と stateTag）。後の 2 つは、印の塗りが右へ 6 はみ出す */
const STATES = ["仕入れの途中", "在庫なし", "少ない", "レジにまだ", "処分価格", "廃番"];
const MARKED = ["値札がまだ", "レジと違う"];

const px = (v) => parseFloat(v) || 0;
const sum = (all) => all.reduce((a, b) => a + b, 0);
/** 部品の中身の幅を返す関数。一覧と右の枠の幅から、順に下りる。計算しない所は NaN */
function ruler(w, list, pane) {
  const style = (e) => w.getComputedStyle(e);
  const seen = (all) => [...all].filter((e) => style(e).display !== "none");
  const inner = (e, whole = outer(e)) => {
    const s = style(e);
    const sides = [s.paddingLeft, s.paddingRight, s.borderLeftWidth, s.borderRightWidth];
    return whole - sum(sides.map(px)) - (/auto|scroll/.test(s.overflowY || s.overflow) ? BAR : 0);
  };
  /** 幅の決まった列と、残りを分ける列。gap は列の間 */
  const share = (room, all, gap = 0) => {
    const rest =
      room - gap * (all.length - 1) - sum(all.map((v) => (v.endsWith("px") ? px(v) : 0)));
    const fr = sum(all.map((v) => (v.endsWith("fr") ? px(v) : 0)));
    return all.map((v) =>
      v.endsWith("px") ? px(v) : v.endsWith("fr") ? (rest * px(v)) / fr : NaN,
    );
  };
  const columns = (table) => {
    const all = seen(table.querySelectorAll("col")).map((c) => style(c).width);
    const n = all.length || Math.max(...[...table.rows].map((r) => seen(r.cells).length));
    const cols = Array.from({ length: n }, (_, k) => (/px$/.test(all[k]) ? all[k] : "1fr"));
    return share(Math.max(px(style(table).minWidth), inner(table.parentElement)), cols);
  };
  const tracks = (e) => {
    const s = style(e);
    const gap = px((s.columnGap || s.gap || "0").split(" ").at(-1));
    const all = s.gridTemplateColumns
      .replace(/minmax\([^,]+, ([^()]+)\)/g, "$1")
      .replace(/repeat\((\d+), ([^()]+)\)/g, (_, n, v) => Array(+n).fill(v).join(" "))
      .split(" ");
    return [share(inner(e), all, gap), gap];
  };
  const outer = (e) => {
    if (e.matches("main > .left")) return list;
    if (e.matches("main > .pane")) return pane;
    const s = style(e);
    if (e.matches("main, body, dialog") || s.position === "absolute") return NaN;
    const up = e.parentElement;
    if (e.matches("td, th")) {
      const row = seen(up.cells); // 縦につないだ升は左に在るので、右から数える
      const span = (all) => sum(all.map((c) => c.colSpan));
      const from = -span(row.slice(row.indexOf(e)));
      return sum(columns(e.closest("table")).slice(from, from + e.colSpan || undefined));
    }
    if (s.width.endsWith("px")) return px(s.width);
    let room = inner(up);
    const { display, flexDirection } = style(up);
    if (display === "flex" && flexDirection !== "column") return NaN;
    if (display === "grid") {
      const [all, gap] = tracks(up);
      const span = Number(/span (\d)/.exec(s.gridColumn)?.[1] ?? 1);
      const at = seen(up.children).indexOf(e) % all.length;
      room = sum(all.slice(at, at + span)) + gap * (span - 1);
    }
    if (s.width.endsWith("%")) return (room * px(s.width)) / 100;
    return e.matches("input") ? NaN : room - px(s.marginLeft) - px(s.marginRight);
  };
  return { inner, style };
}

const did = new Set();
const bad = new Map();
/** 黄色の印。書体の上下の幅で太らず、字の上と下の空きがそろう（D-251 の 5）。Chrome が丸める所も同じに計算する。
 *  2026-12-29 の測り（文字の大きさ 3 段の、印 55 通り）の、合格も不合格も言い当てた。1 つの字は 1 度だけ見る */
const marked = new Map();
function marks(main, style) {
  for (const e of main.querySelectorAll(".mk")) {
    const s = style(e);
    const size = px(s.fontSize);
    const where = `${e.closest("[id]").id} ${e.textContent} ${size}`;
    if (!shown(e) || marked.has(where)) continue;
    // happy-dom は、strong を太くしない
    const bold = e.closest("strong") || /bold|[6-9]00/.test(s.fontWeight);
    const { line, ends } = bold ? BOLD : MEDIUM;
    const all = [...e.textContent.replace(/\s/g, "")].map(ends);
    // canvas の measureText は、字の端を px に切り上げる。掛かりが 0.1px に満たなければ数えない
    const [low, high] = [-Math.min(...all.map((v) => v[0])), Math.max(...all.map((v) => v[1]))].map(
      (v) => Math.ceil(v * size - 0.1),
    );
    // happy-dom は、余白の em を、その字でなく、すぐ上の部品に書いた大きさで px にする
    const outer = e.parentElement.style;
    const was = outer.fontSize;
    outer.fontSize = `${size}px`;
    const [above, below] = [px(style(e).paddingTop), px(style(e).paddingBottom)];
    outer.fontSize = was;
    // 文字の大きさ「小さい」は、画面の全部を 0.9 倍にする
    for (const z of [1, 0.9]) {
      const [up, down] = line.map((v) => Math.round(v * size * z));
      // inline のままなら、行の高さに関わらず、書体の上下の幅の全部を塗る
      const tall = s.display === "inline-block" ? Number(s.lineHeight) * size * z : up + down;
      const base = up + Math.floor((tall - up - down) / 2);
      const top = above * z + base - high * z;
      const bottom = below * z + tall - base - low * z;
      const full = above * z + tall + below * z;
      const text = `黄色の印 ${where}px の ${z} 倍: 上 ${top.toFixed(1)}、下 ${bottom.toFixed(1)}、高さ ${full.toFixed(1)}`;
      marked.set(where, text);
      // 読めない決まり（NaN）も、ここで落ちる
      assert.ok(
        Math.abs(top - bottom) <= 1 && Math.min(top, bottom) > 0,
        `上と下の空きが違う: ${text}`,
      );
      assert.ok(full <= size * z * 1.3, `太りすぎ: ${text}`);
    }
  }
}
/** 今の画面の欄と表を、大きさを替えて全部計算する */
function look() {
  const main = [...d.querySelectorAll("main")].find((m) => !m.hidden);
  const one = main.matches(".one");
  for (const [win, , want, shut] of [...SIZES, SHUT])
    for (const z of [1, 0.9]) {
      const nav = shut || win < 1280 ? 0 : 196;
      const side = Math.min(want, Math.floor(win / z) - nav - (nav ? 720 : 640));
      const list = win / z - nav - (one ? 0 : side);
      const pane = one ? list : side;
      const use = (inPane) =>
        (d.querySelector("style").textContent = solve(css, { win, list, pane: inPane, z }));
      const { inner, style } = ruler(x.w, list, pane);
      // 字の大きさは、枠の中身の幅で決まる。余白と線は、同じ CSS から先に読む
      use(pane);
      const box = main.querySelector(":scope > .pane");
      if (box) use(inner(box, pane));
      const see = (name, t, size, room) => {
        if (Number.isNaN(room)) return;
        did.add(name);
        const short = wide(t) * px(size) - room;
        const k = `${name}: 「${t}」が入らない`;
        if (short > 0.5)
          bad.set(k, [...(bad.get(k) ?? []), `${win}・枠 ${side}・${z}: ${short.toFixed(1)}px`]);
      };
      for (const e of main.querySelectorAll("input")) {
        const name = nameOf(e);
        if (!values.has(name) || !shown(e)) continue;
        // 空の間と、直す間は、枠が太くなる
        const was = e.className;
        const rooms = ["", " blank", " bad"].map((c) => {
          e.className = was + c;
          return inner(e);
        });
        e.className = was;
        for (const v of values.get(name)) see(name, v, style(e).fontSize, Math.min(...rooms));
      }
      // 番号も入れる探す欄（D-252 の 6）。横に物が並ぶ欄は、overflow.mjs が描いて見る。同梱の書体で入ればよい
      for (const name of 欄.探す言葉.番号も入れる) {
        const e = [...main.querySelectorAll("input")].find((x) => shown(x) && nameOf(x) === name);
        if (!e) continue;
        const room = inner(e);
        if (Number.isNaN(room)) continue;
        did.add(name);
        const need = sum([..."2900000000017"].map(MEDIUM.em)) * px(style(e).fontSize);
        assert.ok(
          need <= room,
          `探す欄 ${name} に、13 桁の番号（${need.toFixed(1)}px）が入らない。${room.toFixed(1)}px（窓 ${win}・枠 ${side}・${z}）`,
        );
      }
      for (const e of main.querySelectorAll("tbody td")) {
        const t = e.textContent.trim();
        if (!t || !shown(e) || style(e).display === "none" || e.querySelector("input")) continue;
        const last = [...e.querySelectorAll("*")].at(-1) ?? e;
        // 額は 5 桁、数は 4 桁と小数まで。番号は 13 桁で、右の枠の比べる表では折ってよい。字だけの升は、折らないと決めた所を見る
        const number =
          /^[＋−]?(\d{1,2},\d{3}円|\d{1,3}円|\d{1,4}|\d\d?\.\d\d?)$/.test(t) ||
          (/^\d{13}$/.test(t) && !e.closest(".vs"));
        if (!number && (/\d/.test(t) || style(last).whiteSpace !== "nowrap")) continue;
        const table = nameOf(e.closest("tbody[id]") ?? e.closest("table"));
        see(`${table} の升 ${e.cellIndex + 1}`, t, style(last).fontSize, inner(e));
      }
      // 結果の表の名の、切れ目の無い 7 桁の品番と、大きさの 1 語。1 行に入るか、折れるか。折れれば行が高くなり、となりには掛からない
      for (const e of main.querySelectorAll(".res tbody th, tbody td:not(.num) .nw")) {
        if (!shown(e)) continue;
        const { overflowWrap, whiteSpace } = style(e);
        const folds = /anywhere|break-word/.test(overflowWrap) && !/nowrap|^pre$/.test(whiteSpace);
        const [what, long] = e.matches("th") ? ["名", "9999999"] : ["大きさ", e.textContent];
        const table = nameOf(e.closest("tbody[id]") ?? e.closest("table"));
        see(
          `${table} の${what}`,
          folds ? "9" : long,
          style(e).fontSize,
          inner(e.closest("th, td")),
        );
      }
      // 店の版の、商品の一覧の状態。今の見本に出ていない言葉も見る
      const state = main.querySelector("#list td[colspan] ~ .word");
      if (state)
        for (const t of [...STATES, ...MARKED])
          see(
            "店の版の #list の状態",
            t,
            style(state).fontSize,
            inner(state) - (MARKED.includes(t) ? 6 : 0),
          );
      // 在庫の履歴の日付。となりの時刻に左の余白が無いので、太い字で数えても 2px は空ける
      for (const e of main.querySelectorAll("#wlist tr td:first-child"))
        see("#wlist の日付", e.textContent, style(e).fontSize, inner(e) - 2);
      // 同じく増減。m の商品の、いちばん長い数。同梱の書体で入ればよい（控えの書体は、読めなかったときだけ）
      for (const e of main.querySelectorAll("#wlist td:nth-child(5) b"))
        for (const t of ["＋9999.99", "−9999.99"]) {
          const need = sum([...t].map(NOTO)) * px(style(e).fontSize);
          const room = inner(e.parentElement);
          assert.ok(
            need <= room,
            `履歴の増減「${t}」（${need.toFixed(1)}px）が、${room}px に入らない`,
          );
        }
      // 毎日とる時刻の、出る言葉の全部。24 は、browser が「▼」に使う幅の見込み
      for (const o of main.querySelectorAll("#utime option")) {
        const e = o.parentElement;
        e.value = o.value;
        see("#utime", o.textContent, style(e).fontSize, inner(e) - 24);
      }
      marks(main, style);
      // 月の表の 1 日。6 桁の額は、SIZES の大きさのうち、一覧が 720 より狭い所では入らない（となりの額に 7px 掛かる）
      const day = main.querySelector("#cal .grid:not(.yr) button b");
      const most = list < 720 ? "80,480" : "800,480";
      if (day) see("#cal の 1 日", most, style(day).fontSize, inner(day.parentElement));
    }
}

/** 右の面の行。右の枠 280 でも、見出し・日付・動きの名・「売価」が、語の途中で折れない（UI-HIST-D7） */
function folds() {
  const main = d.getElementById("goods");
  const box = d.getElementById("gpane");
  const w = (e, t = e.textContent.trim()) => sum([...t].map(NOTO)) * px(ST(e).fontSize);
  let ST;
  const sides = (e, all = ["paddingLeft", "paddingRight", "borderLeftWidth", "borderRightWidth"]) =>
    sum(all.map((k) => px(ST(e)[k])));
  /** 右の側の、折らない時の幅と、いちばん狭い幅。押せる行は、値と「›」（18px と、空き 4px から、右へ出る 4px を引いた分）。折れるのは wbr の所だけ */
  const right = (e) => {
    const act = e.matches(".act") ? e : e.querySelector(".act");
    if (!act) return [w(e) + sides(e), w(e) + sides(e)];
    const mark = act.querySelector("svg") ? 18 : 0;
    const value = act.querySelector("span");
    const words = value.children.length ? [...value.querySelectorAll(".nw")] : [value];
    assert.ok(
      words.every((x) => [x, x.parentElement].some((y) => ST(y).whiteSpace === "nowrap")),
      `「${act.textContent}」が、途中で折れてよい決まりになっている`,
    );
    const all = words.map((x) => w(act, x.textContent));
    const folds = value.querySelector("wbr") && ST(value).whiteSpace !== "nowrap";
    return [sum(all) + mark, (folds ? Math.max(...all) : sum(all)) + mark];
  };
  /** left の言葉が、right の横か、次の行に、途中で折れずに入るか */
  const fit = (row, left, end, room) => {
    const words = left.children.length ? [...left.children] : [left];
    const [full, least] = right(end);
    const stiff = (e) => ST(e).whiteSpace === "nowrap";
    const min = Math.max(...words.map((e) => (stiff(e) ? w(e) : px(ST(e).fontSize))));
    const base = ST(left).flexBasis === "min-content" ? min : w(left);
    const below = ST(row).flexWrap === "wrap" && base + full > room;
    for (const e of words) {
      const free = below ? room : base + full <= room ? room - full : stiff(e) ? room - least : 0;
      const at = `右の枠の行「${row.textContent}」の「${e.textContent}」（${w(e).toFixed(1)}px）`;
      assert.ok(stiff(e), `${at}が、途中で折れてよい決まりになっている`);
      assert.ok(w(e) <= free, `${at}が、${free.toFixed(1)}px に入らない`);
    }
    assert.ok(least <= room, `右の枠の行「${row.textContent}」の右の側が入らない`);
  };
  const own1 = main.querySelector(".mv2 .rowb");
  for (const [win, side] of [
    [960, 280],
    [1366, 360],
  ]) {
    const list = win - side - (win < 1280 ? 0 : 196);
    const { inner, style } = ruler(x.w, list, side);
    ST = style;
    const use = (pane) =>
      (d.querySelector("style").textContent = solve(css, { win, list, pane, z: 1 }));
    use(side);
    use(inner(box, side));
    const room = inner(box, side);
    const [title, link] = main.querySelector(".mv").children;
    fit(title.parentElement, title, link, room);
    const price = main.querySelector(".slim:not(.mv2) > div");
    assert.match(price.textContent, /^売価\d{5} → \d{5}円$/);
    fit(price, ...price.children, room);
    const row = main.querySelector(".mv2 > div");
    const [dt, dd] = row.children;
    assert.equal(style(title).fontSize, style(dt).fontSize, "見出しと中身の字の大きさ");
    assert.equal(style(title).color, style(box.querySelector("h2")).color, "見出しの色");
    for (const [day, own] of [
      ["今日", true],
      ["2025年12月21日", false],
    ])
      for (const what of ["廃棄・破損", "数を直した", "棚卸しで数えた", "登録したときの数"])
        for (const n of [
          ["−1"],
          ["−1000"],
          ["9999本", "（−9999本）"],
          ["1998.75m", "（−1998.75m）"],
        ]) {
          dt.children[0].textContent = day;
          dt.children[1].textContent = what;
          const value = d.createElement("span");
          value.innerHTML = n.map((x) => `<span class="nw">${x}</span>`).join("<wbr>");
          if (own) own1.querySelector("span").replaceWith(value);
          dd.replaceChildren(own ? own1 : value);
          fit(row, dt, dd, room);
        }
  }
}

/** 取り消す前のダイアログの「記録」の行。全角の空きでだけ折れ、1 かたまりは、いちばん狭い窓でも 1 行に入る（UI-WRITE-D12） */
function asked(record) {
  const win = Math.min(...SIZES.map(([v]) => v));
  const text = css.replaceAll("90vw", `${0.9 * win}px`);
  d.querySelector("style").textContent = solve(text, { win, list: 0, pane: 0, z: 1 });
  const style = (e) => x.w.getComputedStyle(e);
  const w = (e, t = e.textContent) => sum([...t].map(NOTO)) * px(style(e).fontSize);
  const [name, all] = $("arows").querySelectorAll(".all");
  assert.equal(all.textContent, record);
  assert.equal(name.querySelector(".nw"), null, "長い商品の名が、折れない");
  const words = [...all.children];
  assert.deepEqual(
    words.map((e) => e.textContent),
    record.split("　"),
    "「記録」の行が、空きでない所で折れる",
  );
  const box = style($("arows"));
  const names = [...$("arows").querySelectorAll("dt")];
  const room =
    px(style($("adlg")).width) -
    sum([box.paddingLeft, box.paddingRight, box.gap.split(" ").at(-1)].map(px)) -
    Math.max(...names.map((e) => w(e) + px(style(e).marginRight)));
  assert.notEqual(style(all).whiteSpace, "nowrap", "「記録」の行が、空きで折れない");
  for (const e of words) {
    assert.equal(style(e).whiteSpace, "nowrap", `「${e.textContent}」が、途中で折れる`);
    for (const t of [e.textContent, "99998 → 99998円"])
      assert.ok(w(e, t) <= room, `「${t}」（${w(e, t).toFixed(1)}px）が、${room}px に入らない`);
  }
}

let { d, $, click, put, ...x } = await open("", (js) => enlarge(js), 1366);
// 左のメニュー。1 つの項目は 1 行（TD-2086）
for (const e of d.querySelectorAll("nav button")) {
  const { borderRightWidth } = x.w.getComputedStyle(e.parentElement);
  const { marginLeft, marginRight, paddingLeft, paddingRight, gap, fontSize } =
    x.w.getComputedStyle(e);
  const sides = [borderRightWidth, marginLeft, marginRight, paddingLeft, paddingRight];
  const room = 196 - sum(sides.map(px)) - (e.querySelector("svg") ? 24 + px(gap) : 0);
  const need = wide(e.textContent) * px(fontSize);
  assert.ok(need <= room, `左のメニューの「${e.textContent}」: ${need}px が ${room}px に入らない`);
}
const one = (css) => {
  const e = d.querySelector(css);
  assert.ok(e, `「${css}」が無い`);
  return e;
};
const go = (name) => click(one(`nav [data-go=${name}]`));
/** −＋ の間の欄の輪は、欄の中に全部出る。外に出ると、枠と「＋」に隠れる */
const ringed = new Set();
const ring = () => {
  for (const e of d.querySelectorAll("main:not([hidden]) .step input")) {
    if (e.closest("[hidden]")) continue;
    e.focus();
    const { outlineWidth, outlineOffset, boxShadow } = x.w.getComputedStyle(e);
    assert.deepEqual([outlineWidth, outlineOffset, boxShadow], ["3px", "-3px", "none"], nameOf(e));
    ringed.add(nameOf(e));
  }
};
/** 押すたびに見る */
const see = (...all) => {
  for (const css of all) {
    click(one(css));
    ring(); // look より先。happy-dom は、焦点が移っても、1 度計算した値を使い回す
    look();
  }
};
const act = (name) => `[data-act=${name}]`;

look(); // ホーム
go("goods");
see("#nopen", "#nclose");
for (const [name, stop] of [["price"], ["count"], ["loss"], ["lowedit", "lowstop"]]) {
  see(`#gpane ${act(name)}`);
  click(one(`#gpane ${act(stop ?? "stop")}`));
}
see('#list [data-name="Dカン 15mm 10個入り"] td', `#gpane ${act("cut")}`);
click(one(`#gpane ${act("cutstop")}`));
// 売価を直し、廃棄を引いて、右の面に押せる行を並べる。DOM の字を替えて見るので、別の画面を開く前に、商品を選び直す
see('#list [data-name="Dカン 15mm 10個入り"] td', `#gpane ${act("price")}`);
put(one("#gpane [data-job]"), 99998);
see("#ggo", `#gpane ${act("loss")}`);
put(one("#gpane [data-job]"), 1);
see("#ggo");
assert.equal(d.querySelectorAll("#gpane .rowb").length, 2);
folds();
go("boxes");
see("#blist [data-d] td", `#pane ${act("costedit")}`);
click(one(`#pane ${act("noedit")}`));
see(`#pane ${act("slipedit")}`, '#rows [data-k="3"] td', `#pane ${act("change")}`);
go("sales");
see('#slist [data-no="1047"] td', `#spane ${act("shop")}`, "#sgoods", "#stime", "#smonth");
go("take");
see("#tall");
go("config");
see("#clist [data-c=low]", `#cpane ${act("cone")}`, `#cpane ${act("con")}`);
// 登録すると、在庫の履歴に「登録したときの数」が出る
click(one("nav [data-add]"));
see("#gpane [data-go=regist]");
click($("rnojan"));
const sized = { rname: "新しい布", rsize: "900×600mm", rcolor: "赤" }; // 切れ目の無い長い大きさの、となりに色
for (const [id, v] of Object.entries({ ...sized, rprice: 500, rcost: 200, rqty: 9999 }))
  put($(id), v);
ring();
$("rdept").value = $("rdept").options[1].value;
click($("rgo"));
go("goods");
assert.match($("list").textContent, /900×600mm赤/);
look();
go("hist");
look();
// 読めない訳や、探した長い字は、1 行に入らないので折る。折れないと、一覧が横に動く
put($("wq"), "見本に無い字".repeat(9));
const { whiteSpace, overflowWrap } = x.w.getComputedStyle(one("#wlist td[colspan]"));
assert.deepEqual([whiteSpace, overflowWrap], ["normal", "anywhere"], "履歴の一覧の文が折れない");
// 取り消した後の、入れ直す数
go("goods");
see(`#gpane ${act("loss")}`);
put(one("#gpane [data-job]"), 1);
click($("ggo"));
see("#gpane [data-go=hist]", `#wpane ${act("wcancel")}`, "#ago");
// 数も、直した幅も、cm まで在る m の商品
go("goods");
put($("q"), "ゴムひも");
click(one("#list tr td"));
for (const n of ["3997.5", "1998.75"]) {
  click(one(`#gpane ${act("count")}`));
  put(one("#gpane [data-job]"), n);
  click($("ggo"));
}
click(one('#gpane [data-un="0"]'));
asked("今日　数を直した　1998.75m（−1998.75m）");
click($("astop"));
// 売価を変えた結果の、「前」と「新しい」
go("reprice");
put($("xq"), "ファスナー 20cm 紺");
see("#xhits button");
// 今の売価を打つと、状態に「今と同じ」が出る
put(one("#xlist [data-f=price]"), one("#xlist td:nth-child(4)").textContent.replace(/\D/g, ""));
assert.match($("xlist").textContent, /今と同じ/);
look();
put(one("#xlist [data-f=price]"), 99998);
click($("xgo"));
yes($, 1);
look();
click(one("nav [data-add]"));
see("#gpane [data-go=bulk]");
click(one("nav [data-add]"));
see("#gpane [data-go=file]");
x.row("ilist", "売価がない");
look();
// 時刻が読めないときだけ出る、いちばん長い言葉を足して見る
go("backup");
await new Promise((done) => setTimeout(done)); // 裏側の返事を待つ
const none = "決まった時刻にはとりません";
assert.ok(html.includes(none), `「${none}」が、アプリに無い`);
$("utime").insertAdjacentHTML("beforeend", `<option value="">${none}</option>`);
look();

// 店の版は、商品の一覧の列が違う
({ d, $, click, put, ...x } = await open("", (js) => enlarge(js, "store"), 1366));
for (const t of [...STATES, ...MARKED]) assert.ok(html.includes(t), `「${t}」が、アプリに無い`);
go("goods");
look();

assert.deepEqual(
  [...bad].map(([k, all]) => `${k}〔${all.join("、")}〕`),
  [],
);
assert.deepEqual(
  [...values.keys()].filter((name) => !did.has(name)),
  [],
  "計算していない欄",
);
for (const t of [
  ...["#hq", "#xq"], // 横に物が並ばない、番号の探す欄
  "#wlist の升 5",
  "#cal の 1 日",
  "#xdone table.res の升 2",
  "#xdone table.res の名",
  "#list の大きさ",
  "#wlist の日付",
  "#utime",
  "店の版の #list の状態",
  "#rjan",
  "#klist [data-c=jan]",
  "#list の升 5", // 番号
  "#slist の升 2", // 商品ごとの番号
])
  assert.ok(did.has(t), `計算していない所: ${t}`);
// 商品（在庫数・廃棄、知らせる数、ばらす数）・仕入れ・売上・設定・登録・履歴
assert.deepEqual(
  [...ringed],
  [
    "#gpane [data-job][data-u][data-max]",
    "#gpane [data-lown]",
    "#gpane [data-cut=n][data-u][data-max]",
    "#gpane [data-cut][data-u][data-max]",
    "#pane [data-slip][data-u]",
    "#spane [data-shelf]",
    "#cpane [data-low]",
    "#rqty",
    "#wpane [data-redo][data-u][data-max]",
  ],
  "輪を見た欄",
);
for (const at of ["list", "cal"])
  assert.ok(
    [...marked.keys()].some((k) => k.startsWith(`${at} `)),
    `黄色の印を見ていない所: ${at}`,
  );
console.log("OK", did.size, marked.size);
process.exit(0);
