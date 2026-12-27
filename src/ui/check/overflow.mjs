// 全部の画面と窓を、大きい値で開いて回り、欠ける・重なる・はみ出す所を並べる 1 つの HTML を書き出す。
// 使い方: node src/ui/check/build.mjs <アプリ.html> の後に、node src/ui/check/overflow.mjs <アプリ.html> <出力.html>。
// 出力を Windows の Chrome で開き、前に出したまま待つと、数分で DONE と結果が出る。CI では流さない。
// ponytail: 見ない形は 3 つ。直書きの display: none で隠した所（出ていると数える）、字の上下の欠け、選ぶ欄（select）の字の欠け。画面に出たら足す
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { enlarge, nameOf, screenOf, shown, tour } from "./tour.mjs"; // 出力の page では、tour.mjs の本文がそのまま入る

/* global document, window -- measure から main までは、出力の page の中で動く */
// 窓の幅と高さ、右の枠の幅（狭い窓では、出せる幅まで）
const SIZES = [
  [960, 600, 280],
  [960, 600, 480],
  [1280, 680, 360],
  [1366, 768, 360],
  [1366, 768, 480],
  [1920, 1040, 360],
];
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

/** 今の画面を 1 度測る。見つけた物を found(重さ, 部品, 何が, px) へ渡し、字を測った升を返す */
function measure(w, fields, found) {
  const d = w.document;
  const root = [...d.querySelectorAll("dialog")].find((x) => x.open) ?? d.body;
  const style = (e) => w.getComputedStyle(e);
  // 1. 打つ欄。値を入れて測り、元へ戻す
  for (const e of root.querySelectorAll("input")) {
    if (!shown(e) || e.type === "date") continue;
    const kind = fields[nameOf(e)];
    if (!kind) {
      found("種類が分からない", nameOf(e), "kinds.json に無い欄", 0);
      continue;
    }
    if (kind.探す) continue;
    const was = e.value;
    const over = (v) => {
      e.value = v;
      return e.scrollWidth - e.clientWidth;
    };
    const number = /^[\d.]+$/.test(kind.入れる);
    for (const v of kind.測る ?? [kind.入れる])
      found(
        number ? "誤り" : style(e).textOverflow === "ellipsis" ? "" : "名が「…」なしで切れる",
        nameOf(e),
        `「${v}」が欄に入らない`,
        over(v),
      );
    if (number && kind.上限)
      found(
        "受ける上限の値だと欠ける",
        nameOf(e),
        `「${kind.上限}」が欄に入らない`,
        over(kind.上限),
      );
    e.value = was;
  }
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
  const walker = d.createTreeWalker(root, 4);
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    const e = t.parentElement;
    const text = t.data.trim();
    if (!text || e.closest("script, style, option, datalist") || !shown(e)) continue;
    const range = d.createRange();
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
    if (!cut)
      found(
        number ? "誤り" : "名が箱からはみ出す",
        label(box),
        `「${text.slice(0, 14)}」が箱からはみ出す`,
        px,
      );
    for (const r of rects) add(e, r, text.slice(0, 14), e); // 自分の箱で切ってある字も、出ない
  }
  for (const e of root.querySelectorAll("input, select, button"))
    if (shown(e) && e.getClientRects().length) {
      const { left, top, right, bottom } = e.getBoundingClientRect();
      // 探す欄の「×」と、名前の欄の「元の名前に戻す」を置く分は、右に空けてある
      const inner = e.nextElementSibling?.matches(".clr") || e.matches(".named input");
      const room = inner ? parseFloat(style(e).paddingRight) : 0;
      add(e, { left, top, right: right - room, bottom }, "", e.parentElement);
    }
  seen.sort((a, b) => a.v[1] - b.v[1]);
  for (const [k, a] of seen.entries())
    for (let n = k + 1; n < seen.length && seen[n].v[1] < a.v[3]; n++) {
      const b = seen[n];
      if (
        a.e.contains(b.e) ||
        b.e.contains(a.e) ||
        !!a.e.closest("thead") !== !!b.e.closest("thead")
      )
        continue;
      const [x, y] = [0, 1].map((z) => Math.min(a.v[z + 2], b.v[z + 2]) - Math.max(a.v[z], b.v[z]));
      const low = Math.min(a.v[3] - a.v[1], b.v[3] - b.v[1]);
      if (y > low / 2)
        found(
          "誤り",
          label(a.e),
          `「${a.text || nameOf(a.e)}」と「${b.text || nameOf(b.e)}」が重なる`,
          x,
        );
    }
  // 3. 横の scroll と、窓の外に出たボタン・合計。窓の一覧の中のボタンは、scroll すれば出る
  const inList = (e) => {
    for (let p = e.parentElement; p !== root; p = p.parentElement)
      if (/auto|scroll/.test(style(p).overflowY)) return true;
    return false;
  };
  const page = d.documentElement;
  found("誤り", "画面", "画面に横の scroll が出る", page.scrollWidth - page.clientWidth);
  for (const e of root.querySelectorAll("*")) {
    if (e.scrollWidth > e.clientWidth && shown(e) && /auto|scroll/.test(style(e).overflowX))
      found("一覧に横の scroll", nameOf(e), "中が横に動く", e.scrollWidth - e.clientWidth);
    if (
      !e.matches("footer *, dialog button, dialog #csum *") ||
      !e.getClientRects().length ||
      !shown(e)
    )
      continue;
    if (e.matches("dialog button") && inList(e)) continue;
    const r = e.getBoundingClientRect();
    found(
      "誤り",
      nameOf(e),
      "窓の外に出る",
      Math.max(r.right - w.innerWidth, r.bottom - w.innerHeight, -r.left, -r.top),
    );
  }
  return [...cells];
}
/** わざと欠けさせた物と、欠けていない物を置き、見分けられるかを見る。字の幅も、この PC の字で測る */
function selfCheck(win) {
  const d = win.document;
  const box = d.createElement("dialog");
  box.style.cssText =
    "position:absolute;left:0;top:0;margin:0;overflow:visible;font:24px 'BIZ UDPGothic'";
  const at = (left, top, more = "") =>
    `style="font:inherit;position:absolute;left:${left}px;top:${top}px;${more}"`;
  const cut = "width:60px;white-space:nowrap";
  const search = (id, top, room) =>
    `<span ${at(0, top)}><input id="${id}" ${at(0, 0, `box-sizing:border-box;width:200px;padding:0 ${room}px 0 0`)}><button class="clr" ${at(170, 0, "width:30px;padding:0")}>×</button></span>`;
  const named = (id, top, room) =>
    `<div class="named" ${at(0, top)}><label><input id="${id}" ${at(0, 0, `box-sizing:border-box;width:200px;height:46px;padding:0 ${room}px 0 0`)}></label><button id="${id}b" ${at(158, 4, "width:38px;height:38px;margin:0;padding:0")}></button></div>`;
  box.innerHTML = `<input id="narrow" ${at(0, 0, "width:60px")}><input id="wide" ${at(100, 0, "width:200px")}>
<span id="on1" ${at(400, 0)}>12345</span><span id="on2" ${at(420, 0)}>678</span><span id="off" ${at(600, 0)}>9</span>
${search("room", 50, 40)}${search("tight", 100, 0)}${named("half", 250, 48)}${named("half0", 310, 0)}
<span id="dots" ${at(400, 50, `${cut};overflow:hidden;text-overflow:ellipsis`)}>見本の長い名</span><span ${at(462, 50)}>右1</span>
<span id="long" ${at(400, 100, cut)}>見本の長い名</span><span ${at(462, 100)}>右2</span>
<span id="yen" ${at(600, 100, cut)}>99,999円</span>
<div id="list" ${at(0, 150, "width:60px;height:60px;overflow:auto")}><div style="width:900px;height:9000px"></div><button id="inlist">中</button></div>
<button id="out" ${at(0, 9000)}>外</button><footer><b id="foot" ${at(9000, 0)}>外</b></footer>`;
  d.body.append(box);
  box.show();
  const got = [];
  const five = { 入れる: "99998", 上限: "999998" };
  const find = { 探す: true };
  measure(
    win,
    { "#narrow": five, "#wide": five, "#room": find, "#tight": find },
    (level, name, what, px) => {
      if (px > 0.5) got.push(`${level} ${name} ${what}`);
    },
  );
  const pen = d.createElement("canvas").getContext("2d");
  pen.font = "100px 'BIZ UDPGothic'";
  const digit = pen.measureText("0").width;
  box.remove();
  const has = (...words) => got.some((g) => words.every((x) => g.includes(x)));
  return [
    [
      "狭い欄だけを、ふつうの値でも上限の値でも見つける",
      has("誤り #narrow") && has("受ける上限の値だと欠ける #narrow") && !has("#wide"),
    ],
    ["重なる字だけを見つける", has("12345", "678", "重なる") && !has("「9」")],
    ["「×」が字に掛かる探す欄だけを見つける", has("#tight", "×", "重なる") && !has("#room")],
    [
      "「元の名前に戻す」が字に掛かる名前の欄だけを見つける",
      has("#half0", "重なる") && !got.some((g) => /#halfb?[ 」]/.test(g) && g.includes("重なる")),
    ],
    ["隣に掛かる名だけを見つけ、「…」で切った名は数えない", has("右2", "重なる") && !has("右1")],
    [
      "箱からはみ出す金額を「誤り」に出し、「…」で切った名は数えない",
      has("誤り #yen", "箱からはみ出す") && !has("#dots", "箱からはみ出す"),
    ],
    [
      "窓の外のボタンと、下の帯の字だけを見つけ、一覧の中は数えない",
      has("#out ") && has("#foot ") && !has("#inlist"),
    ],
    ["画面と一覧の、横の scroll を見つける", has("誤り 画面 ") && has("一覧に横の scroll #list")],
    [`字は BIZ UDPゴシック（数字の幅 ${digit}、76 のはず）`, Math.abs(digit - 76) < 1],
  ].map(([t, ok]) => `自己検査 ${ok ? "合格" : "不合格"}: ${t}`);
}
/** 境目を矢印で動かし、右の枠を want まで広げる。文字の大きさを替えた後の形も、ここで合う */
function setPane(w, want) {
  w.dispatchEvent(new w.Event("resize"));
  const press = (key, n) => {
    for (let k = 0; k < n; k++)
      w.document
        .getElementById("grip")
        ?.dispatchEvent(new w.KeyboardEvent("keydown", { key, bubbles: true }));
  };
  press("ArrowRight", 13);
  press("ArrowLeft", Math.ceil((want - 280) / 16));
}
/** 全部を回る。open は場面を開き、resize は窓の大きさを替える */
async function run(open, resize, fields, tell) {
  const all = new Map();
  const built = new Set(); // アプリに在る画面と窓
  const screens = new Set();
  const done = new Set();
  const wins = new Set();
  const results = new Set();
  let n = 0;
  const visit = async (w, where) => {
    const d = w.document;
    const at = screenOf(d);
    screens.add(at.id);
    for (const e of d.querySelectorAll("main[id], dialog[id]")) built.add(e.id);
    const css = "input, select, button, .pane h2, dialog h2, dialog thead th"; // 窓は、題と列で見分ける
    const names = [...at.querySelectorAll(css)].filter(shown);
    const told = [...at.querySelectorAll("p, .ng"), ...d.querySelectorAll("#lost > *")].filter(
      shown,
    ); // 知らせは、字でも見分ける
    const key = [
      where,
      ...new Set(names.map((e) => (/^(H2|TH)$/.test(e.tagName) ? e.textContent : nameOf(e)))),
      ...told.map((e) => e.textContent.replace(/\d/g, "9")),
    ].join();
    if (done.has(key)) return;
    done.add(key);
    const was = d.body.dataset.size;
    for (const [wide, high, pane] of SIZES) {
      await resize(w, wide, high);
      for (const [size, name] of Object.entries(TEXT)) {
        d.body.dataset.size = size;
        setPane(w, pane);
        const cells = measure(w, fields, (level, part, what, px) => {
          if (!level || (px <= 0.5 && level !== "種類が分からない")) return;
          const k = `${level}\t${where} ${part}\t${what.replace(/「[^」]*」が箱/, "文字が箱").replace(/「.*」が重なる/, "文字が重なる")}`;
          const x = all.get(k) ?? { px: 0, on: new Set() };
          all.set(k, x);
          if (px > x.px) Object.assign(x, { px, what });
          x.on.add(`${wide}x${high}（枠 ${pane}）${name}`);
        });
        const narrow = d.getElementById("grip")?.getAttribute("aria-valuenow") === "280";
        for (const [t, css] of Object.entries(RESULTS))
          if (
            cells.some(
              (e) =>
                e.closest(css) &&
                (css === "#kdone" || (narrow && /^\d\d,\d{3}円$/.test(e.textContent.trim()))),
            )
          )
            results.add(t);
      }
    }
    d.body.dataset.size = was;
    if (where === "cdlg") wins.add(names.find((e) => e.tagName === "H2").textContent);
    if (++n % 20 === 0) await tell(n);
  };
  const valueOf = (e) => fields[nameOf(e)]?.入れる;
  await tour(open, valueOf, visit);
  done.clear();
  await tour(open, valueOf, visit, { goods: 300, limit: 2, paths: false });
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
      ...[...built].filter((id) => !screens.has(id)),
    ],
  };
}
/** page と、その中の画面の両方で、画面の script より先に動く。例外と、焦点が外れたことを page の failed に残す。
 *  page と画面の間で焦点が移っただけなら、page の hasFocus() は true のまま */
function watch() {
  const top = window.parent;
  window.print = () => {}; // 印刷の窓が開くと、焦点が外れる
  window.addEventListener(
    "error",
    (e) => (top.failed ??= `画面の中で例外 ${e.error?.stack ?? e.message}`),
  );
  window.addEventListener("blur", () => {
    if (!top.document.hasFocus()) top.failed ??= "測っている間に、ほかの窓か番地の欄を押した";
  });
}
/** page の中で動く */
async function main(html, fields, made) {
  const [log, frame0] = [document.createElement("pre"), document.createElement("p")];
  document.body.append(log, frame0);
  const say = (v) => (log.textContent = [made, ...v].join("\n"));
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  let frame;
  const open = async (scene) => {
    window.focus(); // 焦点の在る画面を消すと、page からも焦点が外れる
    frame?.remove();
    window.sessionStorage.clear(); // 場面どうしが共用する。前の場面で戻した結果が残ると、次の場面がそこから始まる
    frame = document.createElement("iframe");
    Object.assign(frame.style, { width: "1366px", height: "768px", border: 0 });
    frame.srcdoc = enlarge(html, scene);
    const loaded = new Promise((ok) => (frame.onload = ok));
    document.body.append(frame);
    await loaded;
    return frame.contentWindow;
  };
  const resize = async (w, wide, high) => {
    Object.assign(frame.style, { width: `${wide}px`, height: `${high}px` });
    const off = () => Math.abs(w.innerWidth - wide) > 1 || Math.abs(w.innerHeight - high) > 1;
    for (let k = 0; k < 50 && off(); k++) await wait(20);
    if (off()) window.failed ??= `窓の大きさが ${wide}x${high} にならない`;
  };
  const check = selfCheck(window);
  // 焦点が無いと、browser は focus の event を起こさず、欄を選ばないまま打った形になる
  say([...check, "この page の中を 1 度押すと、測り始める"]);
  while (!document.hasFocus()) await wait(200);
  watch();
  if (check.some((t) => t.startsWith("自己検査 不合格"))) window.failed ??= "自己検査が不合格";
  const start = Date.now();
  say([...check, "測っています。この page を前に出したまま待つ"]);
  try {
    const { out, lost } = await run(open, resize, fields, async (n) => {
      say([...check, `測っています。${n} 面`]);
      await wait(0);
    });
    if (lost.length) window.failed ??= `測れなかった画面と窓: ${lost.join("、")}`;
    say([
      window.failed ? `ERROR ${window.failed}` : "DONE",
      ...check,
      `${Math.round((Date.now() - start) / 1000)} 秒`,
      ...out,
    ]);
    frame.remove();
  } catch (e) {
    say([`ERROR ${window.failed ? `${window.failed}。その後、` : ""}${e.stack}`, ...check]);
  }
}

const kinds = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, "kinds.json"), "utf8")).欄;
const fields = Object.fromEntries(
  Object.entries(kinds).flatMap(([kind, { 入れる, 測る, 上限, 部品 }]) =>
    部品.map((n) => [n, { 入れる, 測る, 上限, 探す: kind === "探す言葉" }]),
  ),
);
const [from, to] = process.argv.slice(2);
const lib = fs
  .readFileSync(path.join(import.meta.dirname, "tour.mjs"), "utf8")
  .replace(/^export /gm, "");
const git = ["describe", "--always", "--dirty", "--exclude=*"]; // commit していない直しがあれば、-dirty が付く
const made = `版 ${execFileSync("git", git, { cwd: import.meta.dirname, encoding: "utf8" }).trim()}、${fs.statSync(from).mtime.toLocaleString("ja-JP")} に作った ${path.basename(from)}`;
const html = fs
  .readFileSync(from, "utf8")
  .replace("<head>", () => `<head><script>(${watch})()</script>`);
const data = JSON.stringify([html, fields, made]).replaceAll("<", "\\u003c");
fs.writeFileSync(
  to,
  `<!doctype html><meta charset="utf-8"><title>欠けを測る ${made}</title><body>
<script>
${lib}
const SIZES = ${JSON.stringify(SIZES)}, TEXT = ${JSON.stringify(TEXT)}, WINS = ${JSON.stringify(WINS)}, RESULTS = ${JSON.stringify(RESULTS)};
${[measure, selfCheck, setPane, run, watch, main].join("\n")}
main(...${data});
</script>`,
);
