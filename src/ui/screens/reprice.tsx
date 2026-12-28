// 売価の一括変更（#reprice）と、変える商品を選ぶ窓（#pickdlg）。右で選んだ商品を左のリストに入れ、リストの値段を変える
import {
  Fragment,
  type FocusEvent,
  type InputEvent as ReactInputEvent,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import { PRICES, type Win } from "../confirm";
import { all, deptName, saveItem, serKey, serName } from "../data/goods";
import { priceDown, priceStop } from "../data/price";
import type { Change, Item } from "../data/types";
import {
  Btn,
  Field,
  H2,
  List,
  Pane,
  SearchBox,
  Table,
  Words,
  dataOf,
  useMark,
  view,
} from "../parts";
import { $, digits, dlgopen, focusIn, have, plain, yen, yenOr } from "../shared";
import { S } from "../state";
import { narrow } from "./goods";
import { summary } from "./home";

/** リストの 1 行。v は同じ値段の仲間、price と cost は打った数 */
interface Row {
  v: Item[];
  price: number | null;
  cost?: number;
}
export let xrows: Row[] = [];
let old: Row[] | null = null; // 空にする前のリスト
S.xres = null;
S.xback = null;
let done: { rows: string[][]; undo: boolean } | null = null; // 最後に出した結果。隠した後も残る
let hits: { q: string; g: Item[][]; note: string } | null = null;

const rowsView = view(); // 行を作り直す
const lineView = view(); // 打つたびに、行の状態と下の帯だけを描く
const hitsView = view();
const doneView = view();
const pickView = view();

const split = (v: Item[]) => {
  const g = new Map<string, Item[]>();
  for (const i of v) {
    const k = `${serKey(i)}|${i.size}|${i.price}|${i.cost}`;
    g.set(k, [...(g.get(k) ?? []), i]);
  }
  return [...g.values()];
};
function cands(q = $("xq").value, maker = "", dept = "") {
  const words = plain(q).split(/\s+/).filter(Boolean);
  const m = plain(maker.trim());
  const used = new Set(xrows.flatMap((x) => x.v));
  return split(
    all().filter(
      (i) =>
        !i.gone &&
        !i.sale &&
        !used.has(i) &&
        plain(i.supplier).includes(m) &&
        (!dept || deptName(i) === dept) &&
        words.every((x) => plain(`${i.name} ${i.no} ${i.code}`).includes(x)),
    ),
  ).sort((a, b) => a[0].name.localeCompare(b[0].name, "ja", { numeric: true }));
}
const nameOf = (v: Item[]) => (v.length > 1 ? serName(v[0]) : v[0].name);
const meta = (v: Item[]) =>
  `${v.length > 1 ? `${v.length}${v[0].color ? "色" : "つ"}、` : ""}${yenOr(v[0].price)}`;
export const xsum = (f: Pick<Row, "v">[]) => f.reduce((n, x) => n + x.v.length, 0);
/** 新しい原価は連絡に載らないので、今の掛け率のまま見込む（円の下は切り捨て）。今の売価が空なら、原価は変えない */
const costOf = (x: Row) => {
  const i = x.v[0];
  return x.cost ?? (x.price && i.price ? Math.floor((x.price * i.cost) / i.price) : i.cost);
};
const ok = (x: Row): x is Row & { price: number } =>
  x.price !== null && x.price > 0 && x.price < 1e6 && x.price !== x.v[0].price;
const ready = () => xrows.filter(ok);

// ---- 描く
const field = (k: number, f: "price" | "cost") =>
  $("xlist").children[k].querySelector<HTMLInputElement>(`[data-f=${f}]`);
/** 打つたび。欄は作り直さない */
function foot() {
  lineView.patch();
  xrows.forEach((x, k) => {
    const c = field(k, "cost");
    if (c && document.activeElement !== c) c.value = String(costOf(x));
  });
  summary();
}
/** 行を作り直す。ほかの画面で 1 色だけ値段が変わっていれば、行を分ける */
function draw() {
  xrows = xrows.flatMap((x) => {
    const g = split(x.v);
    return g.length > 1 ? g.map((v) => ({ ...x, v })) : [x];
  });
  rowsView.redraw();
  foot();
}
function findHits() {
  const q = $("xq").value.trim();
  const g = q ? cands() : [];
  const no = digits(q);
  const off = no ? all().find((i) => i.no === no && (i.gone === true || i.sale)) : undefined;
  const inn = no && xrows.some((x) => x.v.some((i) => i.no === no));
  const note = off
    ? `${off.name}は、${off.gone ? "廃番" : "処分価格"}の商品です。`
    : inn
      ? "もうリストにあります。"
      : "見つかりません。";
  hits = { q, g, note };
  hitsView.redraw();
}
export function xpaint() {
  if (S.xres) {
    done = { rows: S.xres, undo: !!S.xback };
    doneView.redraw();
  } else doneView.patch();
  draw();
  findHits();
}
function put(v: Item[][]) {
  old = null;
  xrows.push(...v.map((x) => ({ v: x, price: null })));
  $("xq").value = "";
  draw();
  findHits();
}
function toPrice(k: number) {
  const b = field(k, "price");
  b?.focus();
  b?.select();
  b?.scrollIntoView({ block: "nearest" });
}

/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  narrow();
  S.xres = S.xback = null;
  xpaint();
  $("xq").focus();
};

// ---- リスト
function State({ x }: { x: Row }) {
  const now = x.v[0].price ?? 0;
  if (!x.price) return "";
  if (x.price >= 1e6) return <span className="ng">大きすぎる</span>;
  if (x.price === now) return <span className="ng">今と同じ</span>;
  return x.price < now ? "下がる" : "";
}
function Line({ x, k }: { x: Row; k: number }) {
  const i = x.v[0];
  const n = nameOf(x.v);
  return (
    <tr data-k={k} className="end">
      <td>{i.group}</td>
      <td>
        <Words t={i.size} />
      </td>
      <td>
        {x.v.length > 1 ? (
          <>
            {`${x.v.length}${i.color ? "色" : "つ"} `}
            <button
              type="button"
              className="undo"
              data-split={k}
              aria-label={`${n}を1つずつにする`}
            >
              分ける
            </button>
          </>
        ) : (
          i.color
        )}
      </td>
      <td className="num">{yenOr(i.price)}</td>
      <td className="num arrived">
        <Field
          cls={useMark(!x.price, "blank")}
          data-f="price"
          inputMode="numeric"
          autoComplete="off"
          first={x.price ?? ""}
          aria-label={`${n}の新しい売価`}
        />
      </td>
      <td className="num arrived">
        <input
          className="c"
          data-f="cost"
          inputMode="numeric"
          autoComplete="off"
          aria-label={`${n}の新しい原価`}
        />
      </td>
      <td className="word quiet">
        <State x={x} />
      </td>
      <td>
        <button type="button" className="del" data-del={k} aria-label={`${n}をリストから外す`}>
          ×
        </button>
      </td>
    </tr>
  );
}
const rowOf = (e: { target: EventTarget }) => Number(dataOf(e, "tr")?.k);
function typed(e: ReactInputEvent) {
  const x = xrows[rowOf(e)];
  const v = digits((e.target as HTMLInputElement).value);
  if (dataOf(e)?.f === "price") {
    x.price = v ? +v : null;
    x.cost = undefined;
  } else x.cost = v ? +v : undefined;
  foot();
}
function left(e: FocusEvent) {
  const x = xrows.at(rowOf(e));
  if (dataOf(e)?.f === "cost") (e.target as HTMLInputElement).value = x ? String(costOf(x)) : "";
}
/** Enter で、まだ売価の無い次の行へ */
function listKey(e: KeyboardEvent) {
  if (
    e.key !== "Enter" ||
    e.nativeEvent.isComposing ||
    (e.target as HTMLElement).tagName !== "INPUT"
  )
    return;
  e.preventDefault();
  const at = rowOf(e);
  const k = [...xrows.keys()]
    .sort((a, b) => Number(a <= at) - Number(b <= at) || a - b)
    .find((n) => !xrows[n].price);
  if (k === undefined) $("xq").focus();
  else toPrice(k);
}
function listClick(e: MouseEvent) {
  const { split: at, del } = dataOf(e) ?? {};
  if (at !== undefined) {
    const x = xrows[+at];
    xrows.splice(+at, 1, ...x.v.map((i) => ({ ...x, v: [i] })));
    draw();
    toPrice(+at);
  }
  if (del !== undefined) {
    xrows.splice(+del, 1);
    draw();
    findHits();
    $("xq").focus();
  }
}
function Lines() {
  const n = rowsView.useKey();
  lineView.useKey();
  return (
    <List id="xlist" onInput={typed} onBlur={left} onKeyDown={listKey} onClick={listClick}>
      <Fragment key={n}>
        {xrows.map((x, k) => (
          <Line x={x} k={k} key={k} />
        ))}
        {n > 0 && !xrows.length && (
          <tr>
            <td colSpan={8} style={{ fontWeight: 400 }}>
              右で足した商品が、ここに並びます。
            </td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}
/** 空にしても、次に何かを足すまでは元に戻せる */
function clear() {
  if (old) {
    xrows = old;
    old = null;
  } else {
    old = xrows;
    xrows = [];
  }
  draw();
  findHits();
  $("xq").focus();
}
function Head() {
  const n = lineView.useKey();
  const count = xsum(xrows);
  return (
    <header className="hrow">
      <p className="now" id="xnow" role="status">
        <Now n={count} on={rowsView.useKey() > 0} key={n} />
      </p>
      <button
        type="button"
        id="xclear"
        className={old ? "tlink2" : "tlink2 drop"}
        hidden={rowsView.useKey() > 0 && !xrows.length && !old}
        onClick={clear}
      >
        {old ? "元に戻す" : "リストを空にする"}
      </button>
    </header>
  );
}
const Now = ({ n, on }: { n: number; on: boolean }) =>
  n ? (
    <>
      変えるのは<em>{n}</em>商品です。
    </>
  ) : (
    on && "変える商品を足します。"
  );
/** 売価を変える商品。1 行の仲間は、今の値段がみな同じ。在庫がなければ、替える値札もない */
const changes = (f: ReturnType<typeof ready>) =>
  f.flatMap((x) =>
    x.v.map((i) => ({
      who: i,
      no: i.no,
      was: { price: i.price, cost: i.cost },
      to: { price: x.price, cost: costOf(x), tagWait: have(i) > 0 },
    })),
  ) satisfies Change<Item>[];
export function repriceWin(): Win {
  const f = ready();
  const list = changes(f);
  const rest = xrows.length - f.length;
  const tags = list.filter((x) => x.to.tagWait).length;
  return {
    list,
    title: "この売価に変えますか",
    go: "これで変える",
    note: rest ? `まだの行が${rest}つ残ります。` : "",
    sums: [
      ["売価を変える商品", `${list.length}商品`],
      ["値札を替える商品", `${tags}商品`],
    ],
    heads: PRICES,
    rows: f.map((x) => {
      const [{ who: i, was, to }] = changes([x]);
      return {
        who: x,
        no: x.v.map((y) => y.no).join(),
        name: `${nameOf(x.v)}${x.v.length > 1 ? `（${x.v.length}${i.color ? "色" : "つ"}）` : ""}`,
        stop: priceStop(was.price, to.price, to.cost),
        why: priceDown(was.price, to.price, to.cost),
        c: [yenOr(was.price), yen(to.price), yen(was.cost), yen(to.cost)],
      };
    }),
  };
}
function change() {
  const f = ready();
  const list = changes(f);
  const keep = xrows;
  const was = list.map(({ who: { price, cost, tagWait, once } }) => ({
    price,
    cost,
    tagWait,
    once,
  }));
  S.xres = list.map((x) => [x.who.name, yenOr(x.was.price), yen(x.to.price)]);
  for (const { who, to } of list) saveItem(who, { ...to, once: null });
  old = null;
  const moved = new Set<Row>(f);
  xrows = xrows.filter((x) => !moved.has(x));
  S.xback = () => {
    list.forEach((x, k) => {
      saveItem(x.who, was[k]);
    });
    xrows = keep;
  };
  S.back = null;
  xpaint();
  focusIn("xdone", "h2");
}
function Foot() {
  const on = rowsView.useKey() > 0;
  lineView.useKey();
  const f = ready();
  const rest = xrows.length - f.length;
  return (
    <footer>
      <p id="xwill">
        {f.length > 0 && (
          <>
            <b>{xsum(f)}商品</b>の売価を変えます{rest > 0 && `（まだの行が${rest}つ残ります）`}
          </>
        )}
      </p>
      <button id="xgo" hidden={on && !f.length} onClick={change}>
        売価を変える
      </button>
    </footer>
  );
}

// ---- 右の面
function Done() {
  const n = doneView.useKey();
  return (
    <div id="xdone" hidden={!S.xres}>
      {done && (
        <Fragment key={n}>
          <H2>売価を変えました</H2>
          <Table
            heads={["売価", "前", "新しい"]}
            rows={done.rows.map(([name, ...v]) => [name, ...v])}
          />
          <div className="ask">
            <Btn act="xmore" cls="main">
              続けて変える
            </Btn>
            {done.undo && (
              <Btn act="xundo" cls="undo drop">
                取り消す
              </Btn>
            )}
          </div>
        </Fragment>
      )}
    </div>
  );
}
/** 候補は、打った言葉で絞れたときだけ 8 行まで。それより多いときは一覧へ */
function Hits() {
  const n = hitsView.useKey();
  return (
    <div id="xhits">
      {hits && (
        <Fragment key={n}>
          {hits.g.slice(0, 8).map((v, k) => (
            <button type="button" className="pick2" data-act="xadd" data-name={v[0].name} key={k}>
              <span>
                {nameOf(v)}
                <small>{meta(v)}</small>
              </span>
              <b aria-hidden="true">＋</b>
            </button>
          ))}
          {hits.g.length > 8 && (
            <p className="quiet" style={{ marginTop: 10 }}>
              ほか{hits.g.length - 8}行は、一覧で選べます。
            </p>
          )}
          {hits.q && !hits.g.length && <p style={{ marginTop: 14 }}>{hits.note}</p>}
        </Fragment>
      )}
    </div>
  );
}
/** 読む（スキャナーは最後に Enter を送る）と、リストに入って売価の欄へ移る */
function findKey(e: KeyboardEvent<HTMLInputElement>) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  const q = digits(e.currentTarget.value);
  const has = (i: Item) => i.no === q;
  const k = q ? xrows.findIndex((x) => x.v.some(has)) : -1;
  if (k >= 0) {
    $("xq").value = "";
    findHits();
    toPrice(k);
    return;
  }
  const g = cands();
  const v =
    (q ? cands("").find((x) => x.some(has)) : undefined) ?? (g.length === 1 ? g[0] : undefined);
  if (v) {
    put([v]);
    toPrice(xrows.length - 1);
  }
}
function paneClick(e: MouseEvent) {
  const { act, name } = dataOf(e) ?? {};
  if (!act) return;
  if (act === "xadd") {
    const v = cands().find((x) => x[0].name === name);
    if (v) put([v]);
    $("xq").focus();
    return;
  }
  if (act === "xundo") S.xback?.();
  S.xres = S.xback = null;
  xpaint();
  $("xq").focus();
}
function Choose() {
  doneView.useKey();
  return (
    <div id="xpick" hidden={!!S.xres}>
      <H2>変える商品を足す</H2>
      <div className="xfind">
        <SearchBox
          id="xq"
          autoComplete="off"
          placeholder="読む、名前、番号"
          aria-label="変える商品を探す"
          onInput={findHits}
          onKeyDown={findKey}
        />
      </div>
      <Hits />
      <div className="ask">
        <button type="button" id="xopenlist" className="sub2" onClick={openPick}>
          一覧から選ぶ
        </button>
      </div>
    </div>
  );
}

// ---- 変える商品を選ぶ窓。絞り直しても、選んだものは残る
let chosen = new Map<string, Item[]>();
let depts: string[] | null = null;
let seen: Item[][] = []; // 今の絞り方で出ている行
const keyOf = (v: Item[]) => v.map((i) => i.name).join("|");
function pdraw() {
  seen = cands($("pq").value, $("pmaker").value, $("pdept").value);
  pickView.redraw();
}
function openPick() {
  chosen = new Map();
  depts = [...new Set(all().map(deptName))].filter(Boolean);
  pickView.patch();
  $("pq").value = $("xq").value;
  $("pmaker").value = $("pdept").value = "";
  pdraw();
  dlgopen("pickdlg", true);
  $("pmaker").focus();
}
const flip = (v: Item[][], on: boolean) => {
  for (const x of v) {
    if (on) chosen.set(keyOf(x), x);
    else chosen.delete(keyOf(x));
  }
  pdraw();
};
const allOn = () => seen.length > 0 && seen.slice(0, 200).every((x) => chosen.has(keyOf(x)));
function Grid() {
  const n = pickView.useKey();
  return (
    <div id="pgrid">
      <Fragment key={n}>
        {seen.slice(0, 200).map((x, k) => {
          const on = chosen.has(keyOf(x));
          return (
            <button
              type="button"
              data-k={k}
              aria-pressed={on}
              key={k}
              onClick={() => {
                flip([x], !on);
                ($("pgrid").children[k] as HTMLElement).focus();
              }}
            >
              <i aria-hidden="true">{on ? "✓" : ""}</i>
              <span>{nameOf(x)}</span>
              <small>{meta(x)}</small>
            </button>
          );
        })}
        {n > 0 && !seen.length && <p>見つかりません。</p>}
      </Fragment>
    </div>
  );
}
function PickHead() {
  const n = pickView.useKey();
  return (
    <div className="phead">
      <span id="pcount" role="status">
        {n > 0 && `${seen.length}行${seen.length > 200 ? "（先の200行を出しています）" : ""}`}
      </span>
      <button
        type="button"
        id="pall"
        className={n > 0 && allOn() ? "tlink2 drop" : "tlink2"}
        hidden={n > 0 && (!seen.length || seen.length > 200)}
        onClick={() => {
          flip(seen, !allOn());
        }}
      >
        {n > 0 && (allOn() ? "この選択を外す" : `この${Math.min(seen.length, 200)}行を全部選ぶ`)}
      </button>
    </div>
  );
}
function PickFoot() {
  const on = pickView.useKey() > 0;
  const n = xsum([...chosen.values()].map((v) => ({ v })));
  return (
    <div className="pfoot">
      <button
        type="button"
        id="pstop"
        className="tlink2 drop"
        onClick={() => {
          dlgopen("pickdlg", false);
        }}
      >
        やめる
      </button>
      <button
        type="button"
        id="pgo"
        className="go"
        disabled={on && !n}
        onClick={() => {
          const at = xrows.length;
          dlgopen("pickdlg", false);
          put([...chosen.values()]);
          toPrice(at);
        }}
      >
        {on && (n ? `${n}商品をリストに入れる` : "選んでください")}
      </button>
    </div>
  );
}
function Depts() {
  pickView.useKey();
  return (
    <select id="pdept" aria-label="部門で絞る" onChange={pdraw}>
      {depts && <option value="">部門</option>}
      {depts?.map((n) => (
        <option key={n}>{n}</option>
      ))}
    </select>
  );
}
export const Pickdlg = () => (
  <dialog id="pickdlg" aria-labelledby="pickt">
    <h2 id="pickt">変える商品を選ぶ</h2>
    <div className="pfind">
      <SearchBox
        id="pq"
        autoComplete="off"
        placeholder="名前、番号"
        aria-label="名前か番号で絞る"
        onInput={pdraw}
      />
      <SearchBox
        id="pmaker"
        list="nmakers"
        autoComplete="off"
        placeholder="メーカー"
        aria-label="メーカーで絞る"
        onInput={pdraw}
      />
      <Depts />
    </div>
    <PickHead />
    <Grid />
    <PickFoot />
  </dialog>
);
export const Reprice = () => (
  <main id="reprice" className="split" hidden>
    <div className="left">
      <Head />
      <div className="sheet">
        <table>
          <colgroup>
            <col className="x1" />
            <col className="x2" />
            <col className="x3" />
            <col className="x4" />
            <col className="x5" />
            <col className="x6" />
            <col />
            <col className="x7" />
          </colgroup>
          <thead>
            <tr>
              <th>商品</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num">今の売価</th>
              <th className="num">新しい売価</th>
              <th className="num">原価</th>
              <th className="word quiet">状態</th>
              <th />
            </tr>
          </thead>
          <Lines />
        </table>
      </div>
    </div>
    <Pane id="xpane" aria-label="リストに入れる商品" onClick={paneClick}>
      <Done />
      <Choose />
    </Pane>
    <Foot />
  </main>
);
