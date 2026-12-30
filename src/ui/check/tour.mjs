// 全部の画面と窓を開いて回る。parts.mjs は happy-dom で、overflow.mjs が書き出す page は browser で、同じ物を使う。
// page へは文字のまま入れるので、ここでは import を使わない。
// 窓の幅と高さ、右の枠の幅（狭い窓では、出せる幅まで）
export const SIZES = [
  [960, 600, 280],
  [960, 600, 480],
  [1280, 680, 360],
  [1366, 768, 360],
  [1366, 768, 480],
  [1920, 1040, 360],
];
export const shown = (e) => {
  const box = e.closest("dialog");
  return !e.closest("[hidden]") && (!box || box.open);
};
const STATE = /^(on|cur|bad|blank|n|jan|search|text|main|undo|sub2)$/;
const KEYS = /^(act|go|add|c|f|cut|q|crumb|off|house|new|sall|treg|seegone|del|split|once|ok|v)$/;
/** 部品の名。id、無ければ、囲む id と data-*、それも無ければ tag と class。data-u は、数の欄の印 */
export function nameOf(e) {
  if (e.id) return `#${e.id}`;
  if (e.matches(".clr")) return ".clr"; // 探す欄の ×
  if (e.matches("[data-step]")) return "[data-step]"; // −＋
  const at = e.parentElement.closest("[id]:not(#root)");
  const box = at ? `#${at.id}` : "main";
  const data = [...e.attributes]
    .map(({ name, value }) => [name.replace(/^data-/, ""), value, name])
    .filter(
      ([k, , n]) =>
        n !== k && (KEYS.test(k) || e.matches("input, textarea")) && !/^(src|call)$/.test(k),
    )
    .map(([k, v, n]) =>
      /^[a-z]\w*$/i.test(v) && !["u", "house"].includes(k) ? `[${n}=${v}]` : `[${n}]`,
    );
  if (data.length) return `${box} ${data.join("")}`;
  const cls = [...e.classList].find((c) => !STATE.test(c));
  return `${box} ${e.tagName.toLowerCase()}${cls ? `.${cls}` : ""}`;
}
export const GROUP = { INPUT: "欄", TEXTAREA: "欄", SELECT: "選ぶ欄", BUTTON: "ボタン" };
export const ALL = Object.keys(GROUP).join();
/** 1 つの行に 2 つ在る部品の名。「−」と「＋」は、登録では 1 つの名なので、ここで分ける */
export function twice(row) {
  const all = [...row.querySelectorAll(ALL)].map((e) => nameOf(e) + (e.dataset.step ?? ""));
  return all.find((x, k) => all.indexOf(x) < k);
}
/** 今出ている欄とボタンを、中に持つ部品を呼んだ所の印。部品が印を中へ渡さなくても分かるように、React の今の描画の木を読む */
export function callsOf(root) {
  const out = new Set();
  const walk = (first, above) => {
    for (let f = first; f; f = f.sibling) {
      const call = f.memoizedProps?.["data-call"];
      const all = call ? [...above, call] : above;
      const e = f.stateNode;
      if (typeof f.type === "string" && e.matches(ALL) && shown(e)) for (const x of all) out.add(x);
      walk(f.child, all);
    }
  };
  walk(
    root[Object.keys(root).find((k) => k.startsWith("__reactContainer$"))].stateNode.current,
    [],
  );
  return out;
}
export const screenOf = (d) =>
  [...d.querySelectorAll("dialog")].find((x) => x.open) ??
  [...d.querySelectorAll("main")].find((m) => !m.hidden);

// ---- 見本のデータを大きくする。下絵もアプリも、まとめた HTML の文字のまま替える
const NAMES = {
  コットン糸: "コットン糸見本の並太まだら染め大巻", // 名の長さの上限は code にも docs にも無い。17 字は仮に決めた長さ
  ウール毛糸: "ウール毛糸見本の極太まだら染め大巻",
  みどり糸: "見本みどり糸の手芸材料製造", // 問屋は、この後ろに「店」が付く
  あさひ金具: "見本あさひ金具の製造販売部",
  生成り: "生成りとすみれのまだら",
};
const big = (n) => (+n ? 9990 + Math.min(+n, 9) : 0);
const much = (n) => 99900 + (n % 100); // 下 2 桁は残す。値段の違う組は、違うまま
export function enlarge(html, scene = "") {
  let s = html
    .replace(/window\.location(\?)?\.hash( \?\? "")?/, JSON.stringify(scene)) // 初めの 1 か所が、見本の場面
    .replace(/window\.location\.(hash = [^;]+|reload\(\));/g, ";") // 開き直すと、回っている途中で消える
    .replace(/\bbase: 12\.5\b/, "base: 12.55")
    .replace(/\b(base|slip|count|app): ([1-9]\d*)\b(?!\.)/g, (_, k, n) => `${k}: ${big(n)}`)
    .replace(/\b(price|cost|oldCost|reg|clash): (\d{2,})\b/g, (_, k, n) => `${k}: ${much(n)}`)
    .replace(
      /\b(wait|put\d?|ln\d?)\("([^"]+)", (\d+)/g,
      (_, f, name, n) => `${f}("${name}", ${big(n)}`,
    )
    .replace(
      /\bline\("([^"]*)", (-?)(\d+), -?(\d+)\)/g,
      (_, name, m, n, yen) => `line("${name}", ${m}${n > 1 ? 9999 : 1}, ${m}${much(yen)})`,
    )
    .replace(/("29\d{11}", )(\d+)/g, (_, no, n) => no + much(n))
    .replace(/\[2, 3, 4, 2, 0, null,[^\]]*\]/, (v) => v.replace(/\d+/g, big));
  for (const [a, b] of Object.entries(NAMES)) s = s.replaceAll(a, b);
  return s;
}

/** 順に押すだけでは出ない所への道。「css」は押す、「css ← 値」は打つか選ぶ（値の終わりが ⏎ なら Enter も）、「css *」は無くなるまで押す。「css〈字〉」はその字のある物、「?css」は無ければ飛ばす。「×」は窓を閉じる */
const N = (go) => `nav [data-go=${go}]`;
const box = [N("boxes"), "#blist tr〈足りない〉"];
const sure = ["?#cdlg [data-ok][aria-pressed=false] *", "#cdlg #cgo"];
const reg = [N("config"), "#clist [data-c=reg]"];
const link = [...reg, "[data-act=regnew]", "[data-act=reglogin]", "[data-act=regyes]"];
const many = [N("config"), "#clist [data-c=demo]", "[data-act=many]"];
const regist = ["nav [data-add]", "#gpane [data-go=regist]"];
const tags = [N("goods"), "#nopen", "#ntag ← yet", "#nclose", "#ggo", "#cdlg #cgo"];
const restore = ["#ulist tr", "[data-act=uasks]", "[data-act=urun]"];
const maker = ["#rmk", "[data-mq] ← 見本の新しいメーカー", "[data-act=rnew]"];
const PATHS = [
  [
    ...box,
    "#bq ← ファスナー",
    "[data-act=addhit]",
    "#bq ← 並太まだら染め大巻 藤色",
    "[data-act=ungone]",
    "#bq ← ない商品",
    "[data-act=toreg]",
  ],
  [...box, "#rows tr〈足りない〉", "[data-act=send]", "[data-act=came]"],
  [
    ...box,
    "#rows tr〈紺〉",
    "[data-act=costedit]",
    "[data-cost] ← 90",
    "[data-act=costok]",
    "[data-act=once]",
  ],
  // 足せなかった番号が 5 つ並び、数を読めず、選べない日
  [
    ...box,
    ...[1, 2, 3, 4, 5].map((n) => `#bq ← 499999999999${n}⏎`),
    "#rows input ← 2900000000999",
    "#bday ← 2030-01-01",
  ],
  // 前に入れた仕入れを取り消す
  [N("boxes"), "#blist tr:last-child", "#bdel"],
  // 登録しかけの商品は、値札のボタンでなく「決める」で売価を決める
  [
    ...box,
    "#bnew",
    "#klist [data-c=name] ← 新しい糸",
    "#klist [data-c=price] ← 300",
    "#klist [data-c=cost] ← 200",
    "#klist [data-c=dept] ← 毛糸",
    "#kgo",
    "#rows tr〈新しい糸〉",
    "[data-act=costedit]",
    "[data-cost] ← 250",
    "[data-act=costok]",
    "[data-act=change]",
    "[data-act=priceok]",
  ],
  [
    "nav [data-add]",
    "#gpane [data-go=file]",
    "#ilist tr〈売価がない〉",
    "[data-fprice] ← 99998",
    "#ilist tr〈と同じ？〉",
    "[data-act=same]",
    "#ilist tr〈大きさがない〉",
    "[data-act=same]",
    "#ilist tr〈売価が違う〉",
    "[data-act=allprice]",
    "#igo",
    ...sure,
    "#ibye",
    ...tags,
  ],
  [N("sales"), "#sq ← はぎれ", "[data-sall]", "#smonth", "#sgoods"],
  [N("goods"), "#nopen", "#gsort ← fold", "#list tr[data-ser] td", "[data-act=mate]"],
  [
    N("goods"),
    "#q ← 綿テープ",
    "#list tr td",
    "[data-act=oncego]",
    "[data-act=back]",
    "[data-act=oncekeep]",
  ],
  [
    N("goods"),
    "[data-act=loss]",
    "[data-job] ← 1",
    "#ggo",
    "#gpane [data-go=hist]",
    "[data-act=wcancel]",
    "#ago",
  ],
  // 右の枠に、押せる行が 3 つ並ぶ。増減は 4 桁と 1 桁。次は、数も、直した幅も、cm まで在る m の商品
  [
    N("goods"),
    ...[
      "[data-act=loss]",
      "[data-job] ← 9990",
      "#ggo",
      "[data-act=loss]",
      "[data-job] ← 1",
      "#ggo",
    ],
    ...["[data-act=price]", "[data-job] ← 99998", "#ggo"],
    ...["[data-un=price]", "#ago", '[data-un="0"]', "#ago"],
  ],
  [
    ...[N("goods"), "#q ← ゴムひも", "#list tr td"],
    ...["3997.5", "1998.75"].flatMap((n) => ["[data-act=count]", `[data-job] ← ${n}`, "#ggo"]),
    ...["[data-act=loss]", "[data-job] ← 0.25", "#ggo", '[data-un="1"]', "#astop"],
  ],
  // 今日は動いていない商品
  [N("hist"), `#wq ← ${NAMES.生成り}`, "#wspan ← 1", "#wkind ← 棚卸しで数えた", "[data-act=wall]"],
  [...regist, "#rname ← かぎ針", "[data-act=rcopy]"],
  [...regist, ...maker, "[data-act=rnoadd]", "#rmk", ...maker, "[data-act=rhouse]"],
  [...reg, "[data-act=regexp]", N("home"), "#hlink [data-go]"],
  [
    ...link,
    "[data-act=lsame]",
    "#llist tr td",
    "[data-act=lredo]",
    "[data-act=lother]",
    "#llist tr:nth-child(3) td",
    "[data-act=lskip]",
    "#llist tr:nth-child(3) td",
    "[data-act=lredo]",
    "[data-act=lreg]",
  ],
  // 全部合わせた後の、次の商品へ。1 つずつ合わせて、合わせる商品が無くなる
  [...link, ...many, "#lgo", ...sure],
  [...many, "[data-act=useapp] *"],
  // 途中のものを全部残して、ホームへ
  [
    ...regist,
    "#rname ← 途中の商品",
    "nav [data-add]",
    "#gpane [data-go=file]",
    N("reprice"),
    "#xq ← Dカン",
    "[data-act=xadd]",
    ...link,
    N("home"),
  ],
  // 今の内容を残せずに止まり、やめて選び直す。2 度目は「戻しています」のまま（読み直しは enlarge が消す）
  [N("backup"), "#umore", "[data-act=ufail]", ...restore, "[data-act=ustop]", ...restore],
  [
    N("backup"),
    "[data-act=ufail]",
    N("goods"),
    "[data-act=count]",
    "[data-job] ← 3",
    "#ggo",
    N("home"),
    "#lostdo",
  ],
  // 数えた後の仕入れ。確認の窓の行で「もう数えた」を聞く
  [
    N("take"),
    "#tall",
    `#tlist [data-name="${NAMES.コットン糸} 赤"] input ← 4`,
    N("boxes"),
    "#blist tr〈12月22日〉",
    "#go",
    "#crows [data-v=no]",
    "#cyr [data-v=no]",
    "#cdlg #cgo",
  ],
  [N("take"), "#tq ← ない商品", "[data-treg]"],
  // 番号の商品が、絞り込みで外れている
  [N("goods"), "#nopen", "#nmin ← 99999", "#q ← 2900000000001", "#nopen", "[data-act=unhide]"],
  // 保存できず（check/sample/back.ts）、窓の × を 2 回押し、やめる
  [
    N("vendor"),
    "#vadd",
    "[data-vn] ← 失敗の見本",
    "[data-act=vsave]",
    "×",
    "×",
    "#bwait",
    "#lostgo",
  ],
  [
    N("take"),
    "#tzerob",
    "#tlist .chk[aria-pressed=false] *",
    "#tgo",
    ...sure,
    "#tgo",
    "[data-act=inyear]",
    "[data-act=late]",
    "[data-act=stay]",
    "#tgo",
    "#tgo",
    "[data-act=tpaper]",
    "#pback",
    "#tbye",
  ],
];

// ---- 押す・打つ
/** 押す。確認の窓は、開いて 0.5 秒は押せないので待つ。時計を進めてある parts.mjs では、待たない */
async function click(d, e) {
  const was = d.querySelector("dialog[open]");
  e.click();
  await new Promise((done) => setTimeout(done)); // 裏側の返事を待つ
  if (was || !d.querySelector("dialog[open]")) return;
  const from = Date.now();
  while (Date.now() - from < 550) await new Promise((done) => setTimeout(done, 50));
}
function put(w, e, v) {
  e.focus();
  e.value = v.replace("⏎", "");
  e.dispatchEvent(new w.Event(e.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
  if (v.endsWith("⏎"))
    e.dispatchEvent(new w.KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
}
/** 商品を n 個足す。人と同じく、まとめて登録の表に貼る */
async function addGoods(w, n, visit) {
  const d = w.document;
  const press = (at, t) =>
    [...d.querySelectorAll(`${at} button`)].find((b) => b.textContent.includes(t)).click();
  press("nav", "商品を登録");
  press("#gpane", "まとめて登録");
  const rows = Array.from({ length: n }, (_, k) => {
    const m = k % 9 === 0; // 9 つに 1 つは、長さで売る商品
    return [
      NAMES.あさひ金具,
      2900000100000 + k,
      `見本の長い名の飾りボタン${k}番`,
      "18.5cm",
      NAMES.生成り,
    ]
      .concat([99999, 99999, m ? "m" : "個", "手芸等材料", m ? 12.55 : 9999, "棚の一番上の箱"])
      .join("\t");
  });
  const v = new w.Event("paste", { bubbles: true, cancelable: true });
  const head = "メーカー JAN 品名 大きさ 色 売価 原価 単位 部門 数量 備考".split(" ").join("\t");
  v.clipboardData = { getData: () => [head, ...rows].join("\n") };
  d.querySelector("#klist input").dispatchEvent(v);
  await visit(w, "bulk");
  await click(d, d.getElementById("kgo"));
  await visit(w, "cdlg");
  d.querySelector("#cdlg[open] #cgo").click();
}

/** open(場面) で開き、押していない物が無くなるまで押し、押す・打つたびに visit(窓, 場所) を呼ぶ。
 *  valueOf(欄) は打つ値で、undefined なら打たない。keep は、1 つの道を歩く関数を受けて呼ぶ */
export async function tour(
  open,
  valueOf,
  visit,
  { goods = 40, limit = 320, paths = true, keep = (walk) => walk() } = {},
) {
  const menu = [...(await open("")).document.querySelectorAll("nav button")].map(
    (b) => b.dataset.go,
  );
  // 目次の 1 つを 2 回ずつ回る。下の帯のボタンを、先に押す回と、終わりに押す回
  const starts = menu.flatMap((_, k) => [false, true].map((late) => ["", k, late]));
  if (paths) starts.push(...PATHS.map((path) => ["", -1, path]));
  starts.push(
    ["empty", 0, false],
    ["empty", -1, [N("boxes"), "#bnewbox", "#dlist button"]],
    ["empty", -1, [N("config"), "#clist [data-c=demo]"]],
    ["loading", -1, []],
    // 戻した後の結果から。戻せたかが分からない窓と、残さずに戻す面まで
    ["restored", -1, [N("backup"), "[data-act=uundo]", "[data-act=uasks]", "[data-act=urun]"]],
    ["restored", -1, ["[data-act=uclose]", "[data-act=ufail]", ...restore, "[data-act=ugone]"]],
    ["broken", -1, ["[data-act=bootpick]", "[data-act=bootstop]"]],
    // 店の版の仕入れ。選び直す行、保存の失敗、番号を調べられなかった物、済みと、その取り消し
    [
      "store",
      -1,
      [
        ...[N("boxes"), "#blist tr:nth-child(2)", "[data-act=repick]", "#rows input ← 9998"],
        ...[
          "[data-act=costedit]",
          "[data-cost] ← 99999.99",
          "[data-act=costok]",
          "#lostgo",
          "#lostgo",
        ],
        ...[N("boxes"), "#blist tr:nth-child(3)", "#bagain"],
        ...[N("boxes"), "#blist tr:nth-child(6)", "#bdel"],
        ...["#go", "#cgo"],
      ],
    ],
    // 店の版で、名も JAN も同じ別の商品が在る物を捨て、取り消す。下の帯の名に、店内コードが付く
    [
      "store",
      -1,
      [
        ...[N("goods"), "#q ← 2400000000109", "#list tr td", "[data-act=loss]", "[data-job] ← 1"],
        ...["#ggo", '[data-un="0"]', "#ago"], // 見本の裏側は、範囲の在庫を返す
      ],
    ],
    // 店の版の履歴。去年の日・m の数・取り消せない記録・取り消した後（在庫を読めない）・読めない・仕入れへ
    [
      "store",
      -1,
      [
        ...[N("hist"), "#wq ← ゴム", "#wspan ← all", "#wlist tr:nth-child(1)"],
        ...["#wlist tr:nth-child(2)", "[data-act=wbox]", "#trail [data-crumb]", "#wq ← 糸"],
        ...["#wlist tr:nth-child(2)", "[data-act=wcancel]", "#ago", "[data-act=wseen]"],
        ...[
          "#wlist tr:nth-child(1)",
          "[data-act=wcancel]",
          "#ago",
          "[data-redo] ← 9999",
          "[data-act=wredo]",
        ],
        ...["#wkind ← ばらした", "[data-act=wagain]"],
      ],
    ],
  );
  const walk = async (scene, start, late) => {
    const w = await open(scene);
    const d = w.document;
    const home = () => d.querySelectorAll("nav button")[start]?.click();
    if (!scene) await addGoods(w, goods, visit);
    if (Array.isArray(late)) {
      await visit(w, screenOf(d).id);
      for (const step of late) {
        if (step === "×") {
          w.dispatchEvent(new w.Event("cross"));
          await visit(w, screenOf(d).id);
          continue;
        }
        const [, may, css, text = "", v] = /^(\??)(.*?)(?:〈(.*)〉)?(?: ← (.*)| \*)?$/.exec(step);
        const get = () =>
          [...d.querySelectorAll(css)].find((e) => shown(e) && e.textContent.includes(text));
        do {
          const e = get();
          if (!e && may) break;
          if (!e)
            throw new Error(
              `道の途中で「${step}」が無い（${late.join(" → ")}）。画面を変えたなら、tour.mjs の道も直す`,
            );
          if (v === undefined) await click(d, e.querySelector("td") ?? e);
          else put(w, e, v);
        } while (step.endsWith(" *") && get());
        await visit(w, screenOf(d).id);
      }
      return;
    }
    home();
    const did = new Map(); // 部品の名 → 押したときの字
    const fresh = (e, max, name = nameOf(e), text = e.textContent.trim()) => {
      const v = did.get(name) ?? new Set();
      if (v.size >= max || v.has(text)) return false;
      did.set(name, v.add(text));
      return true;
    };
    for (let n = 0, homes = 0; n < limit; n++) {
      const at = screenOf(d);
      await visit(w, at.id);
      const all = (css, box = at) =>
        [...box.querySelectorAll(css)].filter((e) => shown(e) && !e.disabled);
      const find = (css, max, box) => all(css, box).find((e) => fresh(e, max));
      // ほかの目次の画面へ出たら、見るだけで戻る
      const away =
        at.tagName === "MAIN" && start >= 0 && at.id !== menu[start] && menu.includes(at.id);
      if (!away) {
        const topic = at.querySelector(".pane:not([hidden]) h2")?.textContent ?? "";
        for (const e of all("input:not([readonly])")) {
          const v = e.isConnected ? valueOf(e) : undefined;
          if (v === undefined || !fresh(e, 3, `${nameOf(e)} 打つ`, topic)) continue;
          put(w, e, v);
          await visit(w, at.id);
        }
        const foot = () => find("footer button", 4);
        const next =
          all("dialog .need button")[0] ?? // 答えるまで進めない物
          find("dialog .go", 3) ??
          (late ? undefined : foot()) ??
          find(
            ".pane button:not(.clr), .cfoot button, .pfoot button, #crows button, #cyr button",
            3,
          ) ??
          all(".left tbody tr")
            .find((e) => fresh(e, 8, `${e.parentElement.id} の行`))
            ?.querySelector("td") ??
          all("button").find(
            (e) => !e.closest("footer") && !e.matches(".pane .clr") && fresh(e, 3),
          ) ??
          all("button", d.getElementById("bar")).find((e) => !e.dataset.crumb && fresh(e, 2));
        const pick =
          !next &&
          all("select")
            .flatMap((e) => [...e.options].map((o) => [e, o]))
            .find(([e, o]) => fresh(o, 7, `${nameOf(e)} 選ぶ`));
        const end = next || pick ? undefined : (foot() ?? find(".clr", 3));
        if (next) await click(d, next);
        else if (pick) put(w, pick[0], pick[1].value);
        else if (end) await click(d, end);
        else if (at.tagName === "DIALOG") at.close();
        if (next || pick || end || at.tagName === "DIALOG") continue;
      }
      if (start < 0 || homes++ > 25) break;
      home();
    }
  };
  for (const at of starts) await keep(() => walk(...at));
}
