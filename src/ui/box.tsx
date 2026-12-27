// 仕入れの一覧（#boxes）、1 件（#box）、相手を選ぶ窓（#dlg）。下絵 46 の同じ所を JSX に替えたもの
import {
  Fragment,
  memo,
  useState,
  type FocusEvent,
  type InputEvent as ReactInputEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { PRICES, type Win } from "./confirm";
import {
  addLine as keepLine,
  adds,
  costWas,
  countOf,
  deliveries,
  dropLine,
  incoming,
  ln,
  moves,
  over,
  pending,
  priceOf,
  receive,
  removeDelivery,
  restoreDelivery,
  saveDelivery,
  saveLine,
  saveTag,
  short,
  tagLeft,
  yearOf,
} from "./data/box";
import { all as items, saveItem } from "./data/goods";
import { priceStop } from "./data/price";
import { DIRECT, brands, houses } from "./data/regist";
import type { Delivery, Item, Line } from "./data/types";
import {
  Ask,
  Btn,
  Cap,
  Err,
  Field,
  H2,
  Pair,
  SearchBox,
  Slim,
  Stepper,
  Table,
  Told,
  Undo,
  Words,
  mark,
  useMark,
  view,
} from "./parts";
import { kadd } from "./screens/bulk";
import { summary } from "./screens/home";
import { Add, enter, goTo } from "./screens/shell";
import { total } from "./screens/take";
import {
  $,
  NAV,
  R2,
  amount,
  both,
  digits,
  dlgopen,
  focusIn,
  have,
  plain,
  sign,
  yen,
  yenOr,
} from "./shared";
import { S } from "./state";

/** 選んでいる仕入れを、一覧の初めに戻す。復元の後など、別の画面が開いている仕入れを替えたときにも使う */
const resetBox = () => {
  S.dv = deliveries[0] ?? { house: "", day: "", lines: [] };
  S.cur = 0;
};
resetBox();
S.result = null;
S.bgone = null;
S.onceBack = null;
const dv = () => S.dv; // 開いている仕入れ
const cur = () => S.cur; // 右に大きく出している商品
const result = () => S.result; // 在庫に入れた直後だけ、右に結果を出す
let last = "";
let undo: (() => void) | null = null; // 在庫に入れた直後だけ、取り消せる
let edit = ""; // 右で打っている欄（伝票の数か原価、登録しかけの商品の売価）
let hitsFor: string | null = null; // 探している言葉
/** 右の欄のエラー。打ち直して消えた後は、描き直すまで空の text で残る */
let bad: { box: string; text: string } | null = null;
let tooMany: number | null = null; // 数が大きすぎる行

const rowsView = view();
let drawn: Line[] = []; // 出している行。ほかの画面で足した行は、作り直すまで出さない
const paneView = view();
const lineView = view();
const footView = view();
const listView = view();
const dlgView = view();

/** その商品で、まだ人が決めるか待つかしていることを短い言葉で返す */
export function open(l: Line): string[] {
  if (l.arrived === null) return ["数がまだ"];
  const list: string[] = [];
  const s = `${short(l)}${l.i.unit}`;
  const o = `${over(l)}${l.i.unit}`;
  if (short(l) && !l.settled)
    list.push(
      l.choice === "send" ? `あと${s}届く` : l.choice === "slip" ? "伝票を待つ" : `${s}足りない`,
    );
  if (over(l) && l.choice !== "buy" && !l.settled)
    list.push(l.choice === "back" ? `${o}を返す` : `${o}多い`);
  const was = costWas(l);
  if (was && !l.priceChoice) list.push(l.i.cost > was ? "原価が上がった" : "原価が違う");
  if (tagLeft(l)) list.push("値札がまだ");
  return list;
}
/** 入荷前と入荷後。数がまだの商品は入荷後が空き、入れ終えた商品は入れたときの前後を残す */
const inOut = (l: Line): [number, number | null] =>
  pending(l)
    ? [have(l.i), R2(have(l.i) + adds(dv(), l))]
    : (l.log ?? [have(l.i), l.arrived === null ? null : have(l.i)]);
export const waits = (d: Delivery) =>
  d.lines.flatMap((l) => open(l).map((t): [Line, string] => [l, t]));
export const ended = (d: Delivery) => d.lines.length > 0 && !moves(d).length && !waits(d).length;
const points = (d: Delivery): string => both(d.lines.map((l) => [l.arrived ?? 0, l.i.unit]));
export const dnow = (d: Delivery) =>
  !d.lines.length
    ? "まだ商品がありません。"
    : ended(d)
      ? "この仕入れは終わりました。"
      : moves(d).length
        ? `${moves(d).length}商品を、まだ在庫に入れていません。`
        : `残りは${waits(d).length}つです。`;
// 足す商品の候補。押したときも同じ一覧から、押した所の商品を選ぶ。名前と番号は、2 つの商品で同じことがある
const bmatch = (t: string) => {
  const words: string[] = plain(t).split(/\s+/).filter(Boolean);
  return items().filter(
    (i) => !i.gone && words.every((x) => plain(`${i.name} ${i.no} ${i.code ?? ""}`).includes(x)),
  );
};
const gmatch = (t: string) =>
  items().find((i) => i.gone && (i.no === digits(t) || plain(i.name).includes(plain(t))));

// ---- 右の欄
function Entry({
  box,
  label,
  unit,
  children,
}: {
  box: string;
  label?: boolean;
  unit?: string;
  children: (cls: string | undefined) => ReactNode;
}) {
  const ng = bad?.box === box ? bad.text : undefined;
  const field = children(ng && "bad");
  const err = ng && <Err>{ng}</Err>;
  return label ? (
    <>
      <label>
        {field}
        {unit}
      </label>
      {err}
    </>
  ) : (
    <div>
      <Stepper>{field}</Stepper>
      {err}
    </div>
  );
}
const PriceBox = ({ l }: { l: Line }) => (
  <Entry box="price" label unit=" 円">
    {(c) => (
      <input
        data-price=""
        className={c}
        inputMode="numeric"
        defaultValue={priceOf(l) ?? ""}
        aria-label={`${l.i.name}の売価`}
      />
    )}
  </Entry>
);
function Asks({ l }: { l: Line }) {
  const i = l.i;
  const u = i.unit;
  const s = `${short(l)}${u}`;
  const o = `${over(l)}${u}`;
  const was = costWas(l);
  if (edit === "slip")
    return (
      <Ask title="伝票の数">
        <Entry box="slip">
          {(c) => (
            <input
              data-slip=""
              data-u={u}
              className={c}
              inputMode="decimal"
              defaultValue={l.slip ?? l.arrived ?? ""}
              aria-label="伝票の数"
            />
          )}
        </Entry>
        <Btn act="slipok" cls="main">
          決める
        </Btn>
        <Btn act="noedit" cls="undo drop">
          やめる
        </Btn>
      </Ask>
    );
  if (edit === "cost")
    return (
      <Ask title="伝票の原価">
        <Entry box="cost" label unit=" 円">
          {(c) => (
            <input
              data-cost=""
              className={c}
              inputMode="numeric"
              defaultValue={i.cost}
              aria-label="伝票の原価"
            />
          )}
        </Entry>
        <Btn act="costok" cls="main">
          決める
        </Btn>
        <Btn act="noedit" cls="undo drop">
          やめる
        </Btn>
      </Ask>
    );
  if (edit === "price")
    return (
      <Ask title="新しい売価">
        <PriceBox l={l} />
        <Btn act="priceok" cls="main">
          決める
        </Btn>
      </Ask>
    );
  return (
    <>
      {short(l) > 0 &&
        (l.settled ? (
          <Told text={`足りない${s}は、伝票を直しました。`}>
            <Undo />
          </Told>
        ) : l.choice === "send" ? (
          <Ask title={`あと${s}届くのを待つ`}>
            <Btn act="came" cls="main">
              届いた
            </Btn>
            <Undo />
          </Ask>
        ) : l.choice === "slip" ? (
          <Ask title="直した伝票を待つ">
            <Btn act="settle" cls="main">
              受け取った
            </Btn>
            <Undo />
          </Ask>
        ) : (
          <Ask title={`${s}足りない`}>
            <Btn act="send">後で届く</Btn>
            <Btn act="slip">伝票を直してもらう</Btn>
          </Ask>
        ))}
      {over(l) > 0 &&
        (l.settled ? (
          <Told text={`多かった${o}は、返しました。`}>
            <Undo />
          </Told>
        ) : l.choice === "buy" ? (
          <Told text={`多い${o}も買い取ります。`}>{l.put > (l.slip ?? 0) ? null : <Undo />}</Told>
        ) : l.choice === "back" ? (
          <Ask title={`${o}を返す`}>
            <Btn act="settle" cls="main">
              返した
            </Btn>
            <Undo />
          </Ask>
        ) : (
          <Ask title={`${o}多い`}>
            <Btn act="buy">買い取る</Btn>
            <Btn act="back">返す</Btn>
          </Ask>
        ))}
      {was !== null &&
        was > 0 &&
        (!l.priceChoice ? (
          <Ask title={`原価が${Math.abs(i.cost - was)}円${i.cost > was ? "上がった" : "下がった"}`}>
            <Slim
              rows={[
                ["前の原価", `${was}円`],
                ["今回の原価", `${i.cost}円`],
              ]}
            />
            {i.price !== null && <Btn act="keep">{`${i.price}円のまま売る`}</Btn>}
            <Btn act="change">売価を変える</Btn>
            {i.cost < was && <Btn act="once">今回だけ安い</Btn>}
          </Ask>
        ) : l.priceChoice === "once" ? (
          <Told text={`この分が売れたら、原価を${was}円に戻します。`}>
            <Undo act="reprice" />
          </Told>
        ) : l.priceChoice === "keep" ? (
          <Told text={`${i.price}円のまま売ります。`}>
            <Undo act="reprice" />
          </Told>
        ) : l.tagged ? (
          <Told text={`値札${l.tagged.reg ? "とレジ" : ""}を${l.tagged.price}円にしました。`}>
            <Undo act="reprice" />
          </Told>
        ) : (
          <Ask title="新しい売価">
            <PriceBox l={l} />
            <Btn act="tag" cls="main">
              値札を貼った
            </Btn>
            <Undo act="reprice" />
          </Ask>
        ))}
      {!dv().old && (
        <p className="bare lnk">
          <Btn act="slipedit" cls="undo">
            {l.slip === null ? "伝票と数が違う" : "伝票の数を直す"}
          </Btn>
          <Btn act="costedit" cls="undo">
            原価が違う
          </Btn>
          {!l.put && (
            <Btn act="drop" cls="undo drop">
              この商品を消す
            </Btn>
          )}
        </p>
      )}
    </>
  );
}
function PaneBody() {
  // 欄の下にエラーを出すときも、値は、右の欄を作り直すまで作ったときのまま
  const [l] = useState(() => {
    const l = dv().lines.at(cur());
    return l && { ...l, i: { ...l.i } };
  });
  const live = dv().lines.at(cur()); // 「入荷後」だけは、確認の窓で答えると変わる
  if (hitsFor !== null) {
    const q = hitsFor;
    const f = bmatch(q);
    const g = !f.length && gmatch(q);
    if (g)
      return (
        <>
          <H2>廃番の商品です</H2>
          <Slim
            rows={[
              ["商品", `${g.name}（廃番）`],
              ["売価", `${g.price}円`],
              ["店の在庫", `${have(g)}${g.unit}`],
            ]}
          />
          <div className="ask">
            <Btn act="ungone" cls="main">
              廃番をやめて足す
            </Btn>
          </div>
        </>
      );
    if (!f.length)
      return (
        <>
          <H2>店にない商品です</H2>
          <p className="quiet" style={{ marginTop: 8 }}>
            {q.replace(/[<&]/g, "")}
          </p>
          <div className="ask">
            <Btn act="toreg" cls="main">
              ＋ 新しい商品
            </Btn>
          </div>
        </>
      );
    return (
      <>
        <H2>届いた商品を選ぶ</H2>
        {f.slice(0, 8).map((i, k) => (
          <button type="button" className="pick2" data-act="addhit" data-k={k} key={k}>
            {i.name}
            <small>
              {i.supplier}、店の在庫 {have(i)}
              {i.unit}
            </small>
          </button>
        ))}
        {f.length > 8 && (
          <p className="quiet" style={{ marginTop: 10 }}>
            ほか{f.length - 8}商品
          </p>
        )}
      </>
    );
  }
  const done = result();
  if (done)
    return (
      <>
        <H2>在庫に入れました</H2>
        <p className="label">{last}</p>
        <div className="ask bare">
          <Btn act="unrecv" cls="undo drop">
            この仕入れを取り消す
          </Btn>
        </div>
        <Table
          heads={["店の在庫", "入荷前", "入荷後"]}
          rows={done.map((r) => [r.name, r.a, r.b])}
        />
      </>
    );
  if (!l || !live)
    return (
      <>
        <H2>{dv().house}</H2>
        <p className="quiet" style={{ marginTop: 8 }}>
          届いた商品のバーコードを読むと、左に並びます。
        </p>
      </>
    );
  const [a, b] = inOut(live);
  return (
    <>
      <H2>{l.i.name}</H2>
      <p className="label">店の在庫</p>
      <p className="big">
        {b === null ? (
          <Cap t="入荷前">{a}</Cap>
        ) : (
          <Pair a={a} b={b} before="入荷前" after="入荷後" />
        )}
      </p>
      <Slim
        rows={[
          ["届いた数", l.arrived === null ? "—" : `${l.arrived}${l.i.unit}`],
          ...(l.slip === null ? [] : [["伝票の数", `${l.slip}${l.i.unit}`] as [string, string]]),
          ["売価", l.i.price === null ? "—" : `${l.i.price}円`],
          ["原価", `${l.i.cost}円`],
        ]}
      />
      <Asks l={l} />
    </>
  );
}
function Pane() {
  const n = paneView.useKey();
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- 中のボタンと欄の操作を、右の面でまとめて受ける
    <section
      id="pane"
      className="pane"
      aria-label="選んでいる商品"
      onInput={paneInput}
      onKeyDown={paneKey}
      onClick={paneClick}
    >
      <Fragment key={n}>
        <PaneBody />
      </Fragment>
    </section>
  );
}
const paneBox = (k: string) => {
  const box = $("pane").querySelector<HTMLInputElement>(`[data-${k}]`);
  if (!box) throw new Error(`右の欄に ${k} が無い`);
  return box;
};
function ng(box: string, text: string) {
  bad = { box, text };
  paneView.patch();
  paneBox(box).focus();
}
function paneInput(e: ReactInputEvent) {
  if (bad?.text) {
    bad.text = "";
    paneView.patch();
  }
  const b = e.target as HTMLInputElement;
  if (!("price" in b.dataset)) return;
  const v = digits(b.value);
  const price = v ? +v : null;
  const l = dv().lines[cur()];
  // 登録しかけの商品には、貼り替える値札が無い。打った売価を、そのまま登録する売価にする
  if (l.i.draft) {
    saveItem(l.i, { price });
    saveLine(l, { priceChoice: v ? "keep" : null });
  } else saveLine(l, { price });
}
function paneKey(e: KeyboardEvent) {
  if (
    e.key !== "Enter" ||
    e.nativeEvent.isComposing ||
    (e.target as HTMLElement).tagName !== "INPUT"
  )
    return;
  e.preventDefault();
  focusIn("pane", "[data-act=slipok], [data-act=costok], [data-act=priceok], [data-act=tag]");
}
function paneClick(e: MouseEvent) {
  const t = e.target as HTMLElement;
  const act = t.dataset.act;
  if (!act) return;
  if (act === "unrecv") {
    undo?.();
    undo = null;
    S.result = null;
    last = "";
    paint();
    $("go").focus();
    return;
  }
  if (act === "ungone") {
    const i = gmatch(hitsFor ?? "");
    if (!i) return;
    saveItem(i, { gone: false });
    addLine(i, false);
    return;
  }
  if (act === "addhit") {
    addLine(bmatch(hitsFor ?? "")[Number(t.dataset.k)], false);
    return;
  }
  if (act === "toreg") {
    const q = hitsFor ?? "";
    hitsFor = null;
    if (/^[0-9０-９]+$/.test(q)) kadd(dv(), digits(q));
    else kadd(dv(), "", q);
    return;
  }
  const l = dv().lines[cur()];
  const i = l.i;
  if (act === "slipedit") edit = "slip";
  else if (act === "costedit") edit = "cost";
  else if (act === "noedit") edit = "";
  else if (act === "slipok" || act === "costok") {
    const box = act === "slipok" ? "slip" : "cost";
    const v: number | string =
      act === "slipok" ? (amount(paneBox(box).value, i.unit).n ?? "") : digits(paneBox(box).value);
    if (v === "" || +v >= 1e6 || (act === "costok" && !+v)) {
      ng(box, v !== "" ? "数を確かめる" : "数を打つ");
      return;
    }
    if (act === "slipok") {
      saveLine(l, { slip: +v === l.arrived ? null : +v, choice: null, settled: false });
    } else {
      const was = l.oldCost ?? i.cost;
      saveItem(i, { cost: +v, ...(i.once?.l === l ? { once: null } : {}) });
      saveLine(l, { oldCost: was === +v ? null : was, priceChoice: null, tagged: null });
    }
    edit = "";
  } else if (act === "drop") {
    dropLine(dv(), cur());
    S.cur = Math.max(0, Math.min(cur(), dv().lines.length - 1));
    brows();
    paint();
    $("bq").focus();
    return;
  } else if (act === "undo") {
    saveLine(l, { choice: null, settled: false });
  } else if (act === "settle") saveLine(l, { settled: true });
  else if (act === "came") {
    saveLine(l, { arrived: l.slip, choice: null });
    setQty(cur(), l.arrived);
  } else if (act === "once") {
    saveLine(l, { priceChoice: act });
    saveItem(i, { once: { cost: l.oldCost, day: dv().day, l } });
  } else if (act === "keep" || (act === "change" && i.draft)) {
    saveLine(l, { priceChoice: "keep" });
    if (act === "change") edit = "price";
  } else if (act === "change") saveLine(l, { priceChoice: act });
  else if (act === "reprice") {
    if (l.priceChoice === "once") saveItem(i, { once: null });
    saveLine(l, { priceChoice: null, price: undefined, tagged: null });
  } else if (act === "tag" || act === "priceok") {
    if (!((priceOf(l) ?? 0) > 0)) {
      ng("price", "売価を打つ");
      return;
    }
    if (act === "tag") saveTag(l);
    else edit = "";
  } else saveLine(l, { choice: act });
  paint();
  ($("pane").querySelector("input") ?? $("pane").querySelector<HTMLElement>("h2"))?.focus();
}

// ---- 届いた商品の一覧
const bword = (l: Line) => {
  const t = open(l)[0];
  const n = pending(l);
  return t
    ? mark(t)
    : n > 0 && l.put
      ? `あと${n}${l.i.unit}入れる`
      : n < 0
        ? mark(`${-n}${l.i.unit}多い`)
        : l.put
          ? "入れた"
          : l.i.draft
            ? "新しい商品"
            : "";
};
/** 届いた数の欄。中身は打った人のもので、行を作り直すまで入れ直さない */
function Arrived({ l }: { l: Line }) {
  const [name] = useState(l.i.name);
  return (
    <Field
      cls={useMark(l.arrived === null, "blank")}
      inputMode="numeric"
      autoComplete="off"
      readOnly={!!dv().old}
      first={l.arrived ?? ""}
      aria-label={`${name}の届いた数`}
    />
  );
}
function Row({ l, k }: { l: Line; k: number }) {
  const [a, b] = inOut(l);
  const [i] = useState({ ...l.i }); // 名前は、行を作り直すまで作ったときのまま。ほかの画面で直しても、開き直すと変わる
  const on = !result() && hitsFor === null && k === cur();
  return (
    <tr data-k={k} className={on ? "end cur" : "end"}>
      <td>{i.group}</td>
      <td>
        <Words t={i.size} />
      </td>
      <td>{i.color}</td>
      <td className="num was">{a}</td>
      <td className="num arrived">
        <Arrived l={l} />
      </td>
      <td className="num stock">{b ?? "—"}</td>
      <td className={open(l).length ? "word" : "word quiet"}>
        {tooMany === k ? (
          <span className="ng" role="alert">
            数が大きすぎる
          </span>
        ) : (
          bword(l)
        )}
      </td>
    </tr>
  );
}
function Rows() {
  const n = rowsView.useKey();
  lineView.useKey();
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- 行の中の欄の操作を、一覧でまとめて受ける
    <tbody
      id="rows"
      onFocus={rowFocus}
      onClick={rowClick}
      onInput={rowInput}
      onBlur={rowBlur}
      onKeyDown={rowKey}
    >
      <Fragment key={n}>
        {drawn.map((l, k) => (
          <Row l={l} k={k} key={k} />
        ))}
      </Fragment>
    </tbody>
  );
}
const at = (e: { target: EventTarget }) => {
  const tr = (e.target as HTMLElement).closest("tr");
  if (!tr) throw new Error("行の外の操作");
  return tr;
};
function rowFocus(e: FocusEvent) {
  const k = Number(at(e).dataset.k);
  if (k !== cur() || result() || hitsFor !== null) select(k);
}
function rowClick(e: MouseEvent) {
  const tr = at(e);
  select(Number(tr.dataset.k));
  tr.querySelector("input")?.focus();
}
function rowInput(e: ReactInputEvent) {
  const k = Number(at(e).dataset.k);
  const l = dv().lines[k];
  S.cur = k;
  const { n: v } = amount((e.target as HTMLInputElement).value, l.i.unit);
  saveLine(l, { arrived: v !== null && v < 1e4 ? v : null, choice: null, settled: false });
  S.result = null;
  edit = "";
  paint(v !== null && v >= 1e4 ? k : null);
}
function rowBlur(e: FocusEvent) {
  const l = dv().lines.at(Number(at(e).dataset.k));
  if (l) (e.target as HTMLInputElement).value = String(l.arrived ?? "");
}
function rowKey(e: KeyboardEvent) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  $("bq").focus();
}
const qty = (k: number): HTMLInputElement | null | undefined =>
  $("rows").children.item(k)?.querySelector("input");

const setQty = (k: number, v: number | null) => {
  const box = qty(k);
  if (box) box.value = String(v);
};

// ---- 描く
/** 行を作り直す（欄の中身も入れ直す） */
export function brows() {
  drawn = [...dv().lines];
  rowsView.redraw();
}
/** 今の状態で描き直す。big は、数が大きすぎた行 */
export function paint(big: number | null = null) {
  tooMany = big;
  bad = null;
  lineView.patch();
  paneView.redraw();
  summary();
}
/** 上の帯と下の帯。summary() から呼ぶ */
export function boxfoot() {
  footView.redraw();
}
export const select = (k: number) => {
  S.cur = k;
  S.result = null;
  hitsFor = null;
  edit = "";
  paint();
};
const nextOf = () => {
  const w = dv().lines.findIndex((l) => open(l).length);
  return w < 0 ? Math.max(0, dv().lines.length - 1) : w;
};
/** back は、道筋で戻ったとき。登録の途中で「もう一度保存」が通っていれば、結果が出る */
export function openBox(d: Delivery, back = false) {
  if (!back) S.result = null;
  S.dv = d;
  S.cur = nextOf();
  hitsFor = null;
  edit = "";
  $("bq").value = "";
  if (!d.old && !S.result) last = "";
  enter({ go: "box", d }, "in");
  brows();
  paint();
  (d.old ? $("pane").querySelector<HTMLElement>("h2") : $("bq"))?.focus();
}
/** バーコードは 1 回読むと 1 つ増える。名前で選んだときは、数を打つ欄へ移る */
function addLine(i: Item, scan: boolean) {
  const lines = dv().lines;
  let k = lines.findIndex((l) => l.i === i);
  if (k < 0) {
    k = keepLine(dv(), ln(i, scan ? 1 : null));
    brows();
  } else if (scan) {
    const l = lines[k];
    saveLine(l, { arrived: (l.arrived ?? 0) + 1, choice: null, settled: false });
    setQty(k, l.arrived);
  }
  $("bq").value = "";
  select(k);
  const row = $("rows").children[k];
  if ("scrollIntoView" in row) row.scrollIntoView({ block: "nearest" });
  if (scan) $("bq").focus();
  else {
    qty(k)?.focus();
    qty(k)?.select();
  }
}
function find(e: ReactInputEvent<HTMLInputElement>) {
  const t = e.currentTarget.value.trim();
  hitsFor = t && !/^[0-9０-９]+$/.test(t) ? t : null;
  edit = "";
  paint();
}
function findKey(e: KeyboardEvent<HTMLInputElement>) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  const t = e.currentTarget.value.trim();
  if (!t) return;
  const same =
    dv().lines.find((l) => l.i.no === digits(t))?.i ??
    items().find((i) => !i.gone && i.no === digits(t));
  const f = bmatch(t);
  if (same) addLine(same, true);
  else if (f.length === 1) addLine(f[0], false);
  else {
    hitsFor = t;
    paint();
  }
}
/** 右の面の「値札を貼った」。打ち間違いらしい売価のときだけ出す */
export function priceWin(): Win | null {
  const l = dv().lines[cur()];
  const { i, oldCost } = l;
  const price = priceOf(l);
  const stop = price ? priceStop(i.price, price, i.cost) : undefined; // 空と 0円は、窓より先に断る
  if (!stop) return null;
  const c = [yenOr(i.price), yenOr(price), yenOr(oldCost), yen(i.cost)];
  return {
    list: [{ who: l, no: i.no, was: { price: i.price }, to: { price, cost: i.cost } }],
    title: "この売価に変えますか",
    go: "これで変える",
    sums: [],
    heads: PRICES,
    rows: [{ who: l, no: i.no, name: i.name, stop, c }],
  };
}
/** 伝票の日付の答えで決まる、払う年と、棚卸しの金額に入れるか。cut が無いのは、12月分が翌年の問屋 */
const payDay = (yes: boolean, cut: boolean) =>
  yes
    ? `${cut ? "12月の締めに入る分です。" : "11月までの分なので、年内払いです。"}年末の棚卸しの金額に入れます。`
    : `${cut ? "12月の締めの後" : "12月分"}なので、翌年払いです。年末の棚卸しの金額には入れません。`;
export function boxWin(): Win {
  const d = dv();
  const list = incoming(d);
  const left = d.lines.filter((l) => l.arrived === null).length;
  const year = yearOf(d);
  return {
    list,
    title: "この内容で在庫に入れますか",
    from: `${d.house}から、${d.day}に届いた分`,
    go: "これで入れる",
    sums: [
      ["商品", `${list.length}商品`],
      [
        "入れる数",
        both(
          list.map(({ who, to }) => [to.n, who.i.unit]),
          "点",
        ),
      ],
      ["仕入れの金額", yen(list.reduce((n, x) => n + total([x.to]), 0))],
    ],
    ask: year.asks
      ? {
          text: `伝票の日付は、${year.cut ? `12月${year.cut}日` : "11月30日"}までですか`,
          yes: "はい",
          no: "いいえ",
          v: year.v,
          set: (a) => {
            saveDelivery(d, { year: [year.cut, a] });
          },
          say: year.v && payDay(year.v === "yes", !!year.cut),
        }
      : undefined,
    note: left ? `数がまだの${left}商品は、入れずに残します。` : "",
    heads: [
      ["商品"],
      ["入れる数", 104, "num"],
      ["入荷前", 86, "num was"],
      ["入荷後", 86, "num aft"],
      ["金額", 158, "num"],
    ],
    rows: list.map(({ who: l, was, to }) => {
      const { i } = l;
      const u = i.unit;
      const count = countOf(d, l);
      const why: string[] = [];
      if (i.draft) why.push(`新しい商品。売価${yenOr(to.price)}`);
      if (short(l) && !l.settled) why.push(`伝票は${l.slip}${u}。${short(l)}${u}足りない`);
      if (over(l) && l.choice !== "buy" && !l.settled)
        why.push(`伝票は${l.slip}${u}。多い${over(l)}${u}は入れません`);
      const before = costWas(l);
      if (before)
        why.push(
          `原価が${yen(before)}から${yen(to.cost)}に${to.cost > before ? "上がった" : "下がった"}`,
        );
      if (to.price === null) why.push("新しい売価がまだ");
      return {
        who: l,
        no: i.no,
        name: i.name,
        ask: count.asks
          ? {
              text: `この${to.n}${u}は、もう数えましたか`,
              yes: "はい",
              no: "まだ",
              v: count.v,
              set: (a) => {
                saveLine(l, { counted: [count.at, a] });
                lineView.patch(); // 打ちかけの欄は作り直さない
                paneView.patch();
              },
              say: count.v === "yes" ? "数えた数に入っているので、在庫は増えません。" : "",
            }
          : undefined,
        stop: tagLeft(l) ? undefined : priceStop(undefined, to.price, to.cost),
        why,
        c: [[sign(to.n), u], was.have, R2(was.have + to.add), yen(total([to]))],
      };
    }),
  };
}
function put() {
  const list = incoming(dv());
  const n: string = both(
    list.map(({ who, to }) => [to.n, who.i.unit]),
    "点",
  );
  const t = new Date();
  const got = receive(dv(), list);
  S.result = got.done;
  undo = got.undo;
  last = `${t.getHours()}時${String(t.getMinutes()).padStart(2, "0")}分に${n}を入れました。`;
  S.back = null;
  hitsFor = null;
  edit = "";
  $("bq").value = "";
  paint();
  focusIn("pane", "h2");
}
function remove() {
  const d = dv();
  const k = removeDelivery(d);
  if (S.kfrom === d) S.kfrom = null;
  resetBox();
  brows();
  paint();
  goTo(NAV("boxes"), "nav");
  S.bgone = [d, k];
  boxlist();
  $("bundo").focus();
}

function Now() {
  const [, a, n, b] = /^(\D*)(\d*)([\s\S]*)$/.exec(dnow(dv())) ?? [];
  return (
    <>
      {a}
      {n && <em>{n}</em>}
      {b}
    </>
  );
}
function Head() {
  const n = footView.useKey();
  const d = dv();
  return (
    <>
      <header className="hrow">
        <p className="now" id="now" role="status">
          <Now key={n} />
        </p>
        <button
          type="button"
          id="bdel"
          className="tlink2 drop"
          hidden={!d.lines.length || d.lines.some((l) => l.put)}
          onClick={remove}
        >
          この仕入れを消す
        </button>
      </header>
      <div className="find" id="bfind" hidden={!!d.old}>
        <SearchBox
          id="bq"
          autoComplete="off"
          placeholder="届いた商品のバーコードを読む、名前を打つ"
          aria-label="届いた商品を足す"
          onInput={find}
          onKeyDown={findKey}
        />
        <Add
          id="bnew"
          when={(at) => at.go === "box" && !at.d?.old}
          onClick={() => {
            kadd(S.dv);
          }}
        >
          ＋ 新しい商品
        </Add>
      </div>
    </>
  );
}
function Foot() {
  footView.useKey();
  const d = dv();
  const move = moves(d);
  const count = move.reduce((n, l) => n + pending(l), 0);
  const finished = ended(d);
  return (
    <footer>
      <p id="will">
        {move.length ? (
          <>
            <b>
              {count > 0 ? "＋" : ""}
              {both(
                move.map((l) => [pending(l), l.i.unit]),
                "点",
              )}
            </b>
            {move.length}商品
          </>
        ) : finished ? (
          d === deliveries[0] || !d.old ? (
            last
          ) : (
            ""
          )
        ) : d.lines.length ? (
          "残りはホームに出しておきます。"
        ) : (
          ""
        )}
      </p>
      <button id="go" hidden={!move.length} onClick={put}>
        在庫に入れる
      </button>
      <button id="bye" data-go="boxes" hidden={!finished}>
        仕入れの一覧へ
      </button>
    </footer>
  );
}
export const Box = memo(function Box() {
  return (
    <main id="box" className="split" hidden>
      <div className="left">
        <Head />
        <div className="sheet">
          <table>
            <colgroup>
              <col className="b1" />
              <col className="b2" />
              <col className="b3" />
              <col className="b4" />
              <col className="b5" />
              <col className="b6" />
              <col />
            </colgroup>
            <thead>
              <tr>
                <th>商品</th>
                <th>大きさ</th>
                <th>色・柄</th>
                <th className="num was">入荷前</th>
                <th className="num">届いた数</th>
                <th className="num stock">入荷後</th>
                <th className="word quiet">状態</th>
              </tr>
            </thead>
            <Rows />
          </table>
        </div>
      </div>
      <Pane />
      <Foot />
    </main>
  );
});

// ---- 仕入れの一覧
export function boxlist() {
  listView.redraw();
}
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  S.bgone = null;
  boxlist();
  $("bnewbox").focus();
};
function Dword({ d }: { d: Delivery }) {
  const w = waits(d);
  if (ended(d)) return "済み";
  if (!w.length) return "入れていない";
  return (
    <>
      {mark(w[0][1])}
      {w.length > 1 && <span className="more">ほか{w.length - 1}</span>}
    </>
  );
}
const Part = ({ t, v }: { t: string; v: Delivery[] }) =>
  v.length > 0 && (
    <>
      <tr className="part">
        <td colSpan={5}>{t}</td>
      </tr>
      {v.map((d) => (
        <tr data-d={deliveries.indexOf(d)} className="end" key={deliveries.indexOf(d)}>
          <td>
            <button className="pick" style={{ fontWeight: 700 }}>
              {d.house}
            </button>
          </td>
          <td>{d.day}</td>
          <td className="num">{d.lines.length}</td>
          <td className="num">{points(d)}</td>
          <td className={waits(d).length ? "word" : "word quiet"}>
            <Dword d={d} />
          </td>
        </tr>
      ))}
    </>
  );
export const Boxes = memo(function Boxes() {
  const n = listView.useKey();
  // 開くまでは空（下絵は boxlist() を呼ぶまで描かない）
  const v = n ? deliveries : [];
  const now = v.filter((d) => !ended(d));
  const gone = S.bgone;
  return (
    <main id="boxes" className="split one" hidden>
      <div className="left">
        <div className="find addrow">
          <p id="bwill" role="status">
            {!n
              ? ""
              : gone
                ? `${gone[0].house} ${gone[0].day}の仕入れを消しました。`
                : now.length
                  ? `途中の仕入れが${now.length}つあります。`
                  : "途中の仕入れはありません。"}
          </p>
          <button
            type="button"
            id="bundo"
            className="tlink2"
            hidden={!gone}
            onClick={() => {
              if (!S.bgone) return;
              const [d, k] = S.bgone;
              S.bgone = null;
              restoreDelivery(d, k);
              boxlist();
              summary();
              $("bnewbox").focus();
            }}
          >
            元に戻す
          </button>
          <Add id="bnewbox" when={(at) => at.go === "boxes"} onClick={newBox}>
            ＋ 新しい仕入れ
          </Add>
        </div>
        <div className="sheet">
          <table>
            <colgroup>
              <col className="d1" />
              <col className="d2" />
              <col className="d3" />
              <col className="d4" />
              <col />
            </colgroup>
            <thead>
              <tr>
                <th>仕入れ先</th>
                <th>届いた日</th>
                <th className="num">商品</th>
                <th className="num">点数</th>
                <th className="word quiet">状態</th>
              </tr>
            </thead>
            {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-noninteractive-element-interactions -- 行の中のボタンの操作を、一覧でまとめて受ける */}
            <tbody
              id="blist"
              onClick={(e) => {
                const k = (e.target as HTMLElement).closest("tr")?.dataset.d;
                if (k) openBox(deliveries[+k]);
              }}
            >
              <Fragment key={n}>
                <Part t="途中" v={now} />
                <Part t="済み" v={v.filter(ended)} />
                {n > 0 && !v.length && (
                  <tr>
                    <td colSpan={5} style={{ cursor: "auto" }}>
                      まだ仕入れはありません。
                    </td>
                  </tr>
                )}
              </Fragment>
            </tbody>
          </table>
        </div>
      </div>
    </main>
  );
});

// ---- 相手を選ぶ窓
const Pick = ({ names }: { names: string[] }) => {
  const used = (n: string) => {
    const k = deliveries.findIndex((d) => d.house === n);
    return k < 0 ? 999 : k;
  };
  return [...names]
    .sort((a, b) => used(a) - used(b))
    .map((n) => (
      <button type="button" className="pick2" data-house={n} key={n}>
        {n}
      </button>
    ));
};
export function newBox() {
  dlgView.redraw();
  dlgopen("dlg", true);
  focusIn("dlist", "button");
}
function dlgClick(e: MouseEvent) {
  const { house, new: add } = (e.target as HTMLElement).dataset;
  if (add) {
    dlgopen("dlg", false);
    goTo(NAV("vendor"), "in");
    $("vh").click();
    $("vadd").click();
    return;
  }
  if (!house) return;
  dlgopen("dlg", false);
  openBox({ house, day: "12月22日", lines: [] });
}
export const Dlg = memo(function Dlg() {
  const n = dlgView.useKey();
  const none = !brands.length && !houses.length;
  const direct = brands.filter((b) => !b.house).map((b) => b.name);
  return (
    <dialog id="dlg" aria-labelledby="dlgt">
      <h2 id="dlgt">{n > 0 && none ? "先に、仕入れ先を足します" : "どこから届きましたか"}</h2>
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- 中のボタンの操作を、窓の一覧でまとめて受ける */}
      <div id="dlist" onClick={dlgClick}>
        {n > 0 && (
          <Fragment key={n}>
            {none ? (
              <button type="button" className="go" data-new="1">
                ＋ 新しい問屋
              </button>
            ) : (
              <>
                <Pick names={houses.map((h) => h.name)} />
                {direct.length > 0 && (
                  <>
                    <p>{DIRECT}</p>
                    <Pick names={direct} />
                  </>
                )}
              </>
            )}
          </Fragment>
        )}
      </div>
      <button
        type="button"
        id="dstop"
        className="link drop"
        onClick={() => {
          dlgopen("dlg", false);
        }}
      >
        やめる
      </button>
    </dialog>
  );
});
