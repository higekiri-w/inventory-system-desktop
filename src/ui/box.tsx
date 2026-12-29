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
import { confirm, kept, PRICES, type Win } from "./confirm";
import {
  BAD_DAY,
  MAX_QTY,
  addLine as keepLine,
  adds,
  askBoxes,
  askDraft,
  askRecord,
  blockOf,
  cancelJob,
  commitJob,
  committed,
  copyOf,
  costOf,
  costWas,
  countOf,
  dateOf,
  dayOk,
  deleteJob,
  deliveries,
  dropLine,
  incoming,
  keepJob,
  ln,
  moves,
  newDelivery,
  now,
  oldest,
  over,
  pending,
  plus,
  priceOf,
  questionsJob,
  readCost,
  receive,
  removeDelivery,
  restoreDelivery,
  saveDelivery,
  saveLine,
  saveTag,
  short,
  stockJob,
  tagLeft,
  unreceive,
  yearOf,
  type Incoming,
} from "./data/box";
import { all as items, saveItem } from "./data/goods";
import { priceStop } from "./data/price";
import { DIRECT, brands, houses } from "./data/regist";
import { post, send } from "./data/send";
import type { Delivery, Item, Line, Qty } from "./data/types";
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
import { same } from "./screens/goods";
import { Add, crumbs, enter, goTo, leave } from "./screens/shell";
import { amt, total } from "./screens/take";
import {
  $,
  NAV,
  R2,
  amount,
  both,
  dayName,
  digits,
  dlgopen,
  focusIn,
  have,
  into,
  neg,
  noOf,
  pickAll,
  plain,
  resume,
  seek,
  sign,
  soon,
  stock,
  touched,
  yen,
  yenOr,
} from "./shared";
import { S, on } from "./state";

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
let tooMany: number | null = null; // もう 1 つ足すと、数が大きすぎる行
let dirty = false; // 数の欄に打って、まだ積んでいない
let missed: string[] = []; // 足せなかった番号
let dayBad = false; // 届いた日の欄が、選べない日
let why = ""; // 右の面の題の下に出す、断られた訳と、在庫がマイナスの知らせ。次に描くまで
let read = false; // 仕入れの一覧を読んだ
let first = "bnewbox"; // 一覧を開いたときに、焦点を置く所
/** 右の面の押しか返事で、右の面の中身が替わった時（UI-WRITE-D1） */
let turned = 0;

const rowsView = view();
let drawn: Line[] = []; // 出している行。ほかの画面で足した行は、作り直すまで出さない
const paneView = view();
const lineView = view();
const footView = view();
const dayView = view(); // 届いた日の欄。別の仕入れを開いた時と、書いてある日に戻す時だけ作り直す
const listView = view();
const dlgView = view();

/** 打った数の単位。数え方が替わった行は、選び直すまで前のまま */
const unitOf = (l: Line) => l.unit ?? l.i.unit;
/** 数の欄の、受けない字。一部だけ入れられない間は、0 も受けない */
const wrong = (l: Line) => {
  if (l.typed === undefined) return l.arrived === 0 && !on("boxRest") ? "数を確かめる" : "";
  const big = amount(l.typed, unitOf(l), MAX_QTY).n !== null;
  return big ? "数が大きすぎる" : "数を確かめる";
};
/** その商品で、まだ人が決めるか待つかしていることを短い言葉で返す */
export function open(l: Line): string[] {
  if (l.pick) return ["商品を選び直す"];
  if (wrong(l)) return [wrong(l)];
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
const inOut = (l: Line): [Qty, Qty | null] =>
  pending(l)
    ? [plus(l.i, 0), plus(l.i, adds(dv(), l))]
    : (l.log ?? [plus(l.i, 0), l.arrived === null ? null : plus(l.i, 0)]);
export const waits = (d: Delivery) =>
  d.lines.flatMap((l) => open(l).map((t): [Line, string] => [l, t]));
export const ended = (d: Delivery) =>
  !!d.rec || (d.lines.length > 0 && !moves(d).length && !waits(d).length);
const points = ({ rec, lines }: Delivery): string =>
  both(
    rec
      ? [
          [rec.pieces, ""],
          [rec.metres, "m"],
        ]
      : lines.map((l) => [l.arrived ?? 0, l.i.unit]),
  );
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
  const has = seek(t);
  return items().filter((i) => !i.gone && has(`${i.name} ${i.code ?? ""}`, i.no));
};
const gmatch = (t: string) =>
  items().find((i) => i.gone && (i.no === noOf(t) || plain(i.name).includes(plain(t))));
/** 番号の全部が合う商品。登録しかけの商品も、この仕入れの分は見る。番号でなければ undefined（UI-RCV-D3） */
const exact = (t: string) =>
  same(t, [
    ...items(),
    ...dv()
      .lines.map((l) => l.i)
      .filter((i) => i.draft),
  ]);
/** 打った字に合う、足せる商品と、廃番の商品 */
const hits = (t: string) => {
  const v = exact(noOf(t));
  const f = v?.filter((i) => !i.gone) ?? bmatch(t);
  return { f, gone: f.length ? undefined : v ? v.at(0) : gmatch(t) };
};
/** 選び直す行の候補。読んだ番号に合う商品か、数え方が替わった商品そのもの */
const again = (l: Line) =>
  l.auto?.length ? [...new Set(l.auto.flatMap((n) => hits(n).f))] : l.i.gone ? [] : [l.i];

// ---- 右の欄
function Entry({
  box,
  unit,
  children,
}: {
  box: string;
  unit?: string;
  children: (cls: string | undefined) => ReactNode;
}) {
  const ng = bad?.box === box ? bad.text : undefined;
  const field = children(ng && "bad");
  return (
    <div>
      {unit ? (
        // label で囲まない（goods.tsx の JobAsk と同じ）
        <span>
          {field}
          {unit}
        </span>
      ) : (
        <Stepper>{field}</Stepper>
      )}
      {ng && <Err>{ng}</Err>}
    </div>
  );
}
const PriceBox = ({ l }: { l: Line }) => (
  <Entry box="price" unit=" 円">
    {(c) => (
      <input
        {...pickAll}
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
              {...pickAll}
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
      <Ask title="原価（税抜）">
        <Entry box="cost" unit=" 円">
          {(c) => (
            <input
              {...pickAll}
              data-cost=""
              className={c}
              inputMode="decimal"
              defaultValue={costOf(l)}
              aria-label="原価（税抜）"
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
  if (l.pick && !dv().old)
    return (
      <>
        <Ask title="商品を選び直す">
          {again(l).map((x, k) => (
            <button type="button" className="pick2" data-act="repick" data-k={k} key={k}>
              {x.name}
              <small>
                {x.supplier}、店の在庫 {stock(x)}
                {x.unit}
              </small>
            </button>
          ))}
        </Ask>
        <p className="bare lnk">
          <Btn act="drop" cls="undo drop">
            この商品を消す
          </Btn>
        </p>
      </>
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
          {on("boxRest") && (
            <Btn act="slipedit" cls="undo">
              {l.slip === null ? "伝票と数が違う" : "伝票の数を直す"}
            </Btn>
          )}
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
    const { f, gone: g } = hits(q);
    if (g)
      return (
        <>
          <H2>廃番の商品です</H2>
          <Slim
            rows={[
              ["商品", `${g.name}（廃番）`],
              ["売価", `${g.price}円`],
              ["店の在庫", `${stock(g)}${g.unit}`],
            ]}
          />
          {on("boxRest") && (
            <div className="ask">
              <Btn act="ungone" cls="main">
                廃番をやめて足す
              </Btn>
            </div>
          )}
        </>
      );
    if (!f.length)
      return (
        <>
          <H2>店にない商品です</H2>
          <p className="quiet" style={{ marginTop: 8 }}>
            {q.replace(/[<&]/g, "")}
          </p>
          {on("regist") && (
            <div className="ask">
              <Btn act="toreg" cls="main">
                ＋ 新しい商品
              </Btn>
            </div>
          )}
        </>
      );
    const list = exact(noOf(q)) ? f : f.slice(0, 8); // 番号の全部が合う商品は、ほかに選ぶ所が無いので全部出す
    return (
      <>
        <H2>届いた商品を選ぶ</H2>
        {list.map((i, k) => (
          <button type="button" className="pick2" data-act="addhit" data-k={k} key={k}>
            {i.name}
            <small>
              {i.supplier}、店の在庫 {stock(i)}
              {i.unit}
            </small>
          </button>
        ))}
        {f.length > list.length && (
          <p className="quiet" style={{ marginTop: 10 }}>
            ほか{f.length - list.length}商品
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
        <Why />
        <p className="label">{last}</p>
        <div className="ask bare">
          <Btn act="unrecv" cls="undo drop">
            この仕入れを取り消す
          </Btn>
        </div>
        <Table heads={["店の在庫", "入荷前", "入荷後"]} rows={done} />
      </>
    );
  if (!l || !live)
    return (
      <>
        <H2>{dv().house}</H2>
        <Why />
        <p className="quiet" style={{ marginTop: 8 }}>
          届いた商品のバーコードを読むと、左に並びます。
        </p>
      </>
    );
  const [a, b] = inOut(live);
  return (
    <>
      <H2>{l.i.name}</H2>
      <Why />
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
          ["届いた数", l.arrived === null ? "—" : `${l.arrived}${unitOf(l)}`],
          ...(l.slip === null ? [] : [["伝票の数", `${l.slip}${l.i.unit}`] as [string, string]]),
          ["売価", l.i.price === null ? "—" : `${l.i.price}円`],
          ["原価（税抜）", `${costOf(l)}円`],
        ]}
      />
      <Asks l={l} />
    </>
  );
}
/** 題の下に出す文。patch で、欄を作り直さずに出す */
function Why() {
  paneView.useKey();
  return why && <Err>{why}</Err>;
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
  resume(paneBox(box));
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
/** 原価の欄を閉じる。「やめる」のほかは、全部ここを通り、打った原価に決める。読めなければ、その欄へ戻して false（UI-RCV-D2） */
function shutCost() {
  if (edit !== "cost") return true;
  const box = paneBox("cost");
  const { n, why: no } = readCost(box.value);
  if (no || n === null) {
    ng("cost", no || "数を打つ");
    return false;
  }
  edit = "";
  const l = dv().lines[cur()];
  const i = l.i;
  if (!touched.has(box)) return true;
  if (!on("boxRest")) saveLine(l, { cost: n });
  else if (n !== i.cost) {
    const was = l.oldCost ?? i.cost;
    saveItem(i, { cost: n, ...(i.once?.l === l ? { once: null } : {}) });
    saveLine(l, { oldCost: was === n ? null : was, priceChoice: null, tagged: null });
  }
  keep();
  return true;
}
/** 今の仕入れの全部を、列に積む（UI-RCV-D2） */
function keep() {
  dirty = false;
  const d = dv();
  if (!d.lines.length && !d.id) return; // 相手を選んだだけの仕入れは残さない。1 度でも積んだ物は、空でも書く
  post(
    keepJob(d, () => {
      if (d !== dv()) return;
      S.cur = Math.max(0, Math.min(cur(), d.lines.length - 1));
      edit = "";
      dayView.redraw();
      brows();
      paint();
      turned = Date.now();
      crumbs();
    }),
  );
}
/** 移る前と閉じる前。打ちかけを積み、読めない字が在れば、その欄へ戻して false */
export function take() {
  const typing = edit === "cost";
  if (!shutCost()) return false;
  if (dirty) keep();
  if (typing) paint();
  const k = dv().lines.findIndex((l) => l.typed !== undefined);
  if (k < 0 && !dayBad) return true;
  if (k < 0) $("bday").focus();
  else resume(qty(k));
  return false;
}
/** 断られた訳を題の下に出し、焦点を題へ移す。商品を選ぶ面が出ていれば、仕入れの面に戻す */
function deny(text: string) {
  hitsFor = null;
  paint();
  why = text;
  turned = Date.now();
  paneView.patch();
  focusIn("pane", "h2");
}
function paneClick(e: MouseEvent) {
  const t = e.target as HTMLElement;
  const act = t.dataset.act;
  if (soon(e, turned) || !act) return;
  turned = Date.now();
  if (act === "unrecv") {
    if (!on("boxRest")) {
      cancel();
      return;
    }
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
    const q = hitsFor ?? "";
    const no = noOf(q);
    // 番号の全部が合う候補なら、番号を読んだ時と同じに 1 つ足す。手で選んだので、番号は行に残さない
    $("bq").focus();
    addLine(hits(q).f[Number(t.dataset.k)], !!exact(no), no, "");
    return;
  }
  if (act === "toreg") {
    const q = hitsFor ?? "";
    hitsFor = null;
    const no = noOf(q);
    kadd(dv(), no, no ? "" : q);
    return;
  }
  const l = dv().lines[cur()];
  const i = l.i;
  if (act === "slipedit") edit = "slip";
  else if (act === "costedit") edit = "cost";
  else if (act === "noedit") edit = "";
  else if (act === "slipok") {
    const v = amount(paneBox("slip").value, i.unit).n;
    if (v === null || v >= 1e6) {
      ng("slip", v !== null ? "数を確かめる" : "数を打つ");
      return;
    }
    saveLine(l, { slip: v === l.arrived ? null : v, choice: null, settled: false });
    edit = "";
  } else if (act === "costok") {
    if (!shutCost()) return;
  } else if (act === "repick") {
    const x = again(l)[Number(t.dataset.k)];
    // 数え方が替われば、数も打ち直す。3玉を 3m にしない
    const same = unitOf(l) === x.unit;
    saveLine(l, {
      i: x,
      pick: false,
      auto: [],
      unit: undefined,
      ...(same ? {} : { arrived: null, typed: undefined }),
    });
    keep();
    brows();
    paint();
    into(qty(cur()));
    return;
  } else if (act === "drop") {
    dropLine(dv(), cur());
    keep();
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
  if (wrong(l))
    return (
      <span className="ng" role="alert">
        {t}
      </span>
    );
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
      {...pickAll}
      cls={useMark(l.arrived === null, "blank")}
      inputMode="numeric"
      autoComplete="off"
      readOnly={!!dv().old}
      first={l.typed ?? l.arrived ?? ""}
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
  if (k !== cur() || result() || hitsFor !== null || edit === "cost") select(k);
}
function rowClick(e: MouseEvent) {
  const tr = at(e);
  const k = Number(tr.dataset.k);
  const box = tr.querySelector("input");
  // 押したのが欄そのものなら pickAll に任せる。読めない字は、打ちかけのまま直せるようにする
  if (!select(k) || box === document.activeElement) return;
  if (dv().lines[k].typed === undefined) into(box);
  else resume(box);
}
function rowInput(e: ReactInputEvent) {
  const k = Number(at(e).dataset.k);
  const l = dv().lines[k];
  if (dv().old) return;
  const v = (e.target as HTMLInputElement).value;
  const { n, why: no } = amount(v, unitOf(l), MAX_QTY);
  const arrived = no ? null : n;
  saveLine(l, { arrived, typed: no ? v : undefined, choice: null, settled: false });
  dirty = true;
  S.cur = k;
  S.result = null;
  edit = "";
  paint();
}
function rowBlur(e: FocusEvent) {
  const l = dv().lines.at(Number(at(e).dataset.k));
  const box = e.target as HTMLInputElement;
  // ほかの窓へ移っただけなら、打っている途中。「1.0」を「1」にすると、続きの 5 で 15 になる
  if (l && document.activeElement !== box) box.value = String(l.typed ?? l.arrived ?? "");
  if (dirty) keep();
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
  // 読めない字は打ちかけ。作り直した欄でも、戻れば続きを打てる
  drawn.forEach((l, k) => {
    const box = qty(k);
    if (l.typed === undefined || !box) return;
    touched.add(box);
    box.setSelectionRange(l.typed.length, l.typed.length);
  });
}
/** 今の状態で描き直す。big は、もう 1 つ足すと数が大きすぎる行 */
export function paint(big: number | null = null) {
  tooMany = big;
  bad = null;
  why = "";
  lineView.patch();
  paneView.redraw();
  summary();
}
/** 上の帯と下の帯。summary() から呼ぶ */
export function boxfoot() {
  footView.redraw();
}
/** 読めない原価が在れば、選ばずに false */
export const select = (k: number) => {
  if (!shutCost()) return false;
  S.cur = k;
  S.result = null;
  hitsFor = null;
  edit = "";
  paint();
  return true;
};
const nextOf = () => {
  const w = dv().lines.findIndex((l) => open(l).length);
  return w < 0 ? Math.max(0, dv().lines.length - 1) : w;
};
/** again は、同じ仕入れの読み直し。足せなかった番号を残す */
export function openBox(d: Delivery, again = false) {
  S.result = null;
  S.dv = d;
  S.cur = nextOf();
  hitsFor = null;
  edit = "";
  if (!again) missed = [];
  dirty = dayBad = false;
  dayView.redraw();
  $("bq").value = "";
  if (!d.old) last = "";
  enter({ go: "box", d }, "in");
  brows();
  paint();
  turned = Date.now(); // 開いた押しや取り消した押しの 2 回目が、消す・取り消すに当たらないように
  (d.old ? $("pane").querySelector<HTMLElement>("h2") : $("bq"))?.focus();
}
/** 足せなかった番号を、読み続けても残す */
const miss = (no: string) => {
  if (!missed.includes(no)) missed.push(no);
};
/** 番号 no を読むと 1 つ増える。名前で選んだときは、数を打つ欄へ移る。auto は、行に残す番号 */
function addLine(i: Item, scan: boolean, no = "", auto = no) {
  const lines = dv().lines;
  let k = lines.findIndex((l) => l.i === i);
  if (k < 0) {
    k = keepLine(dv(), ln(i, scan ? 1 : null, on("boxRest") ? {} : { cost: i.cost }));
    brows();
  } else if (scan) {
    const l = lines[k];
    const { n, why: big } = amount(String(R2((l.arrived ?? 0) + 1)), i.unit, MAX_QTY);
    // 読めない数か、これ以上足せない数の行には足さない
    if (l.typed !== undefined || big) {
      miss(no);
      select(k);
      if (big) paint(k);
      $("bq").select();
      return;
    }
    saveLine(l, { arrived: n, choice: null, settled: false });
    setQty(k, l.arrived);
  }
  if (auto) saveLine(lines[k], { auto: [...new Set([...(lines[k].auto ?? []), auto])] });
  missed = missed.filter((x) => x !== i.no && x !== i.inst && x !== no);
  keep();
  $("bq").value = "";
  select(k);
  const row = $("rows").children[k];
  if ("scrollIntoView" in row) row.scrollIntoView({ block: "nearest" });
  if (scan) $("bq").focus();
  else into(qty(k));
}
function find(e: ReactInputEvent<HTMLInputElement>) {
  if (!shutCost()) return;
  const t = e.currentTarget.value.trim();
  hitsFor = t && !noOf(t) ? t : null;
  edit = "";
  paint();
}
function findKey(e: KeyboardEvent<HTMLInputElement>) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  const t = e.currentTarget.value.trim();
  if (!t || !shutCost()) return;
  const no = noOf(t);
  const { f } = hits(t);
  // 番号は、全部が合う 1 商品だけに足す。名前は、1 つに決まれば足す
  if (f.length === 1 && exact(no)) addLine(f[0], true, no);
  else if (f.length === 1 && !no) addLine(f[0], false);
  else {
    if (no) miss(no);
    hitsFor = t;
    paint();
    $("bq").select(); // 次に読む番号で置き換わる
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
/** 1/100円まで在る額は、小数 2 桁で */
const fine = (n: number) =>
  n % 1 ? `${n.toLocaleString("ja-JP", { minimumFractionDigits: 2 })}円` : yen(n);
/** 伝票の日付の答えで決まる、払う年と、棚卸しの金額に入れるか */
const payDay = (yes: boolean) =>
  yes
    ? "問屋の締めまでなので、年内払いです。年末の棚卸しの金額に入れます。"
    : "問屋の締めの後なので、翌年払いです。年末の棚卸しの金額には入れません。";
export function boxWin(): Win<Incoming> {
  const d = dv();
  const list = incoming(d);
  const left = d.lines.filter((l) => l.arrived === null).length;
  const { cut, v: year } = yearOf(d);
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
      ["仕入れの金額", yen(total(list.map((x) => x.to)))],
    ],
    ask: cut
      ? {
          text: `伝票の日付は、${dayName(`-${cut}`, "")}までですか`,
          yes: "はい",
          no: "いいえ",
          v: year,
          set: (a) => {
            saveDelivery(d, { year: [cut, a] });
          },
          say: year && payDay(year === "yes"),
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
        c: [[sign(to.n), u], was.have, plus(i, to.add), fine(amt(to.n, to.cost))],
      };
    }),
  };
}
/** 「在庫に入れる」。聞くことを裏側から読み、窓で決めた一覧を、そのまま送る（UI-RCV-D5） */
function put() {
  leave(() => {
    const d = dv();
    // 待つ間に「保存しない」で、前の中身に戻っていることがある
    const no = blockOf(d);
    if (no) {
      paint();
      (typeof no.to === "number" ? qty(no.to) : $(no.to))?.focus();
      return;
    }
    let rev = 0;
    const win = () => {
      rev = d.rev ?? 0;
      return boxWin();
    };
    send({
      ...questionsJob(d, () => {
        lineView.patch(); // 打ちかけの欄は作り直さない
        paneView.patch();
        $("go").focus();
        confirm($("go"), win, (w) => ({
          ...commitJob(d, rev, w, (id) => {
            entered(d, w, id);
          }),
          refused: deny,
        }));
      }),
      refused: deny,
    });
  });
}
/** 入った後。窓と同じ順の結果を右の面に出し、入れた商品を読み直す */
function entered(d: Delivery, w: Win<Incoming>, id: number) {
  const { list } = w;
  const n: string = both(
    list.map(({ who, to }) => [to.n, who.i.unit]),
    "点",
  );
  const t = new Date();
  S.result = kept(w, "入荷前", "入荷後").rows;
  if (on("boxRest")) undo = receive(d, list);
  else committed(d, id, list);
  last = `${t.getHours()}時${String(t.getMinutes()).padStart(2, "0")}分に${n}を入れました。`;
  S.back = null;
  hitsFor = null;
  edit = "";
  missed = [];
  $("bq").value = "";
  crumbs();
  paint();
  turned = Date.now();
  focusIn("pane", "h2");
  if (on("boxRest")) return; // 見本の在庫は、もう動かした
  send(
    stockJob(list, () => {
      paint();
      focusIn("pane", "h2");
    }),
  );
}
/** 途中の仕入れを消す */
function remove() {
  leave(() => {
    const d = dv();
    const gone = () => {
      const k = removeDelivery(d);
      if (S.kfrom === d) S.kfrom = null;
      resetBox();
      dayView.redraw();
      brows();
      paint();
      S.bgone = [d, k];
      first = "bundo";
      goTo(NAV("boxes"), "nav");
    };
    // 「保存しない」で空に戻っていれば、消す物も、元に戻す物も無い
    if (d.lines.length) send({ ...deleteJob(d, true, gone), refused: deny });
    else goTo(NAV("boxes"), "nav");
  });
}
/** 入れた仕入れを取り消し、同じ中身の、途中の仕入れを開く（UI-RCV-D6） */
function cancel() {
  const d = dv();
  if (on("boxRest")) {
    openBox(unreceive(d));
    return;
  }
  const to = copyOf(d);
  send({
    ...cancelJob(d, to, () => {
      enter({ go: "boxes" }, "nav");
      openBox(to);
      const minus = to.lines.map((l) => l.i).filter((i) => have(i) < 0);
      if (minus.length)
        deny(minus.map((i) => `${i.name}の在庫が${neg(have(i))}${i.unit}です。`).join(""));
    }),
    refused: deny,
  });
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
/** 届いた日を選んだ。先の日と、1 年より前の日は受けない（UI-RCV-D4） */
function pickDay(e: ReactInputEvent<HTMLInputElement>) {
  const { value: v } = e.currentTarget;
  dayBad = !dayOk(v);
  if (!dayBad) {
    saveDelivery(dv(), { date: v, day: dayName(v, now()) });
    keep();
    crumbs();
  }
  footView.patch(); // 打ちかけの欄は作り直さない
}
function Head() {
  const n = footView.useKey();
  const day = dayView.useKey();
  const d = dv();
  const put = d.lines.filter((l) => l.put).length;
  return (
    <>
      <header className="hrow">
        <p className="now" id="now" role="status">
          <Now key={n} />
        </p>
        <label id="bdate" hidden={!!d.old || put > 0}>
          届いた日
          <input
            type="date"
            id="bday"
            min={oldest()}
            max={now()}
            defaultValue={dateOf(d)}
            onInput={pickDay}
            key={day}
          />
          {(dayBad || blockOf(d)?.to === "bday") && <Err>{BAD_DAY}</Err>}
        </label>
        <button
          type="button"
          id="bdel"
          className="tlink2 drop"
          // 1 年より前の仕入れは、取り消しても、その日では入れ直せない
          hidden={
            !d.lines.length || (put > 0 && (!!result() || !!d.rec?.gone || dateOf(d) < oldest()))
          }
          onClick={(e) => {
            if (soon(e, turned)) return;
            if (put) cancel();
            else remove();
          }}
        >
          {put ? "この仕入れを取り消す" : "この仕入れを消す"}
        </button>
      </header>
      <p id="bmiss" className="ng" role="status" hidden={!missed.length}>
        足せなかった番号: {missed.join("、")}
      </p>
      <div className="find" id="bfind" hidden={!!d.old}>
        <SearchBox
          id="bq"
          autoComplete="off"
          placeholder="届いた商品のバーコードを読む、名前を打つ"
          aria-label="届いた商品を足す"
          onInput={find}
          onKeyDown={findKey}
        />
        {on("regist") && (
          <Add
            id="bnew"
            when={(at) => at.go === "box" && !at.d?.old}
            onClick={() => {
              kadd(S.dv);
            }}
          >
            ＋ 新しい商品
          </Add>
        )}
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
  const no = blockOf(d);
  const stop = no?.why ?? "";
  return (
    <footer>
      <p id="will">
        {stop ? (
          stop
        ) : d.rec ? (
          d.rec.yen === undefined ? (
            last
          ) : (
            `仕入れの金額 ${yen(d.rec.yen)}`
          )
        ) : move.length ? (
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
      {!on("boxRest") && (
        <button type="button" id="bagain" hidden={!d.blind} onClick={reread}>
          もう一度読む
        </button>
      )}
      <button
        id="go"
        hidden={!move.length && !stop}
        disabled={!!no}
        onClick={(e) => {
          e.preventDefault();
          put();
        }}
      >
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
  boxesBack(first);
  first = "bnewbox";
};
/** 入るたびに読み直す。まとめた後の、古い相手と版を持たない（UI-RCV-D1）。to は、描いた後に焦点を置く所 */
export function boxesBack(to?: string) {
  read = false;
  boxlist();
  if (on("boxRest")) {
    if (to) $(to).focus();
    return;
  }
  send({
    read: true,
    what: "仕入れ",
    ask: askBoxes,
    done: (v) => {
      deliveries.splice(0, deliveries.length, ...v);
      read = true;
      boxlist();
      if (to) $(to).focus();
    },
  });
}
/** 一覧の行を押した。店の版は、その 1 件を読み直して開く */
function openRow(d: Delivery) {
  if (on("boxRest")) openBox(d);
  else if (d.rec)
    send({
      read: true,
      what: d.house,
      ask: () => askRecord(d),
      done: (to) => {
        openBox(to);
      },
    });
  else if (!d.bad) reopen(d);
}
/** 途中の 1 件を読んで開く。今在る物の中身を替える。物を 2 つにすると、道筋に残った古いほうを開いて直せる。
 *  名が替わった行は、今の名に替えて積む */
const reopen = (d: Delivery, again = false) => {
  send({
    read: true,
    what: d.house,
    ask: () => askDraft(d.id),
    done: ({ d: to, renamed }) => {
      saveDelivery(d, to);
      openBox(d, again);
      if (renamed) keep();
    },
  });
};
/** 読んだ番号の相手を、もう一度確かめる */
const reread = () => {
  leave(() => {
    reopen(dv(), true);
  });
};
function Dword({ d }: { d: Delivery }) {
  const w = waits(d);
  if (d.bad) return <span className="ng">開けません</span>;
  if (d.rec?.gone) return "取り消し済み";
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
            {!d.bad && (
              <button className="pick" style={{ fontWeight: 700 }}>
                {d.house}
              </button>
            )}
          </td>
          <td>{d.day}</td>
          <td className="num">{d.bad ? "" : (d.rec?.lines ?? d.lines.length)}</td>
          <td className="num">{d.bad ? "" : points(d)}</td>
          <td className={waits(d).length ? "word" : "word quiet"}>
            <Dword d={d} />
          </td>
        </tr>
      ))}
    </>
  );
export const Boxes = memo(function Boxes() {
  const n = listView.useKey();
  // 開くまでと、今回の読取りが済むまでは空。前に読んだ、古い一覧を使わせない
  const v = n && (read || on("boxRest")) ? deliveries : [];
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
                : !read && !on("boxRest")
                  ? ""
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
              const back = () => {
                S.bgone = null;
                summary();
                boxesBack("bnewbox");
              };
              if (on("boxRest")) {
                restoreDelivery(d, k);
                back();
              } else send(deleteJob(d, false, back));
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
                if (k) openRow(deliveries[+k]);
              }}
            >
              <Fragment key={n}>
                <Part t="途中" v={now} />
                <Part t="済み" v={v.filter(ended)} />
                {n > 0 && !v.length && (read || on("boxRest")) && (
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
const Pick = ({ names, direct }: { names: string[]; direct?: "1" }) => {
  const used = (n: string) => {
    const k = deliveries.findIndex((d) => d.house === n);
    return k < 0 ? 999 : k;
  };
  return [...names]
    .sort((a, b) => used(a) - used(b))
    .map((n) => (
      <button type="button" className="pick2" data-house={n} data-direct={direct} key={n}>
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
  const { house, direct, new: add } = (e.target as HTMLElement).dataset;
  if (add) {
    dlgopen("dlg", false);
    goTo(NAV("vendor"), "in");
    $("vh").click();
    $("vadd").click();
    return;
  }
  if (!house) return;
  dlgopen("dlg", false);
  openBox(newDelivery(house, !!direct));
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
                    <Pick names={direct} direct="1" />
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
