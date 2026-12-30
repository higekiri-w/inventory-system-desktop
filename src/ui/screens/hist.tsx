// 在庫の履歴（#hist）。見るたびに読み、間違えた廃棄と数を取り消す（56）
import { Fragment, type MouseEvent } from "react";
import { askRecord } from "../confirm";
import {
  askItem,
  askLoss,
  askNow,
  askUncount,
  hits,
  key,
  peek,
  saveItem,
  unlossJob,
  type Lost,
} from "../data/goods";
import {
  WHAT,
  reader,
  sameRow,
  since,
  toRow,
  undoable,
  type Answer,
  type StockHistoryGroup,
} from "../data/hist";
import { send, type Job } from "../data/send";
import type { Happened, Item, Qty } from "../data/types";
import { openBox, openRecord, paint } from "../box";
import {
  Btn,
  Err,
  Field,
  H2,
  List,
  Pane,
  SearchBox,
  Slim,
  Stepper,
  dataOf,
  noHit,
  useMark,
  view,
} from "../parts";
import { $, NAV, focusIn, into, pickAll, sign, soon, stock, typedIn } from "../shared";
import { S, on } from "../state";
import { MAX_COUNT, choose, forget, numbers, showGone, turn } from "./goods";
import { bchoose, openDay } from "./sales";
import { openSheet } from "./sheet";
import { goTo } from "./shell";

const KINDS = [
  ...(on("sales") ? ["売れた"] : []),
  ...[WHAT.received, WHAT.disposed, WHAT.transferred, WHAT.adjusted, WHAT.stocktaken],
];
/** 取り消せない記録の、直し方（UI-HIST-D6） */
const FIX: Partial<Record<StockHistoryGroup, string>> = {
  stocktaken: "確定した棚卸しの数のため、取り消せません。",
  registered: "登録したときの数は、取り消せません。",
};
/** 0 件のとき、期間を言う */
const SPAN: Partial<Record<string, string>> = { 30: "この30日の", 7: "この7日の", 1: "今日の" };

S.wpick = null;
let rows: Happened[] = []; // 一覧に出している行
let will = "";
/** 一覧の側。ok は、今の条件の返事を出している。wait は、前の一覧のまま待っている。slow は、待ちが長い。lost は、読めなかった */
let state: "ok" | "wait" | "slow" | "lost" = "wait";
let lostWhy = "";
/** 商品の画面から来たときの、その 1 商品。字を打ち直すと外れる */
let only: Item | null = null;
/** 探す字も商品も無い。すべての期間は、裏側が断る */
let free = true;
/** 出している一覧の条件。書いてから読み終えるまでは空 */
let shownBy = "";
/** 読み直す前に、焦点が在った行 */
let held: Happened | null = null;
/** 取り消した後と、入れ直した後の面。a は前の在庫で、同じかを見るだけ。b は読めた今の在庫。null は、読めていない */
interface Face {
  i: Item;
  title: string;
  a: Qty | null;
  b: Qty | null;
  /** 在庫が同じだったときの文 */
  stay: string;
  /** 入れ直せる廃棄 */
  lost?: Lost;
}
let face: Face | null = null;
/** 断られた訳と、数の欄の誤り */
let denied = "";
let bad = "";
/** 右の面が替わった時。素早い 2 回目を、替わった中身で受けない（UI-WRITE-D1） */
let turned = 0;
const listView = view(); // 件数と、期間の欄も
const paneView = view();
const list = reader(() => {
  show([], "slow");
});

/** 一覧を入れ替える。取り消した後の面は、打った数も残すので、描き直さない（UI-HIST-D3） */
function show(v: Happened[], to: typeof state) {
  const at = document.activeElement;
  const k = at?.closest<HTMLElement>("#wlist tr")?.dataset.k;
  if (k !== undefined) held = rows[+k];
  const inside = $("wpane").contains(at);
  rows = v;
  state = to;
  listView.redraw();
  if (!face) paneView.redraw();
  if (inside && !face) focusIn("wpane", "h2");
  if (!held || to !== "ok") return;
  if (document.activeElement === document.body) {
    const n = rows.findIndex((e) => sameRow(e, held));
    if (n < 0) focusIn("wpane", "h2");
    else $("wlist").querySelectorAll<HTMLElement>(".pick")[n].focus();
  }
  held = null;
}
/** 今の条件で読む。画面に入る・戻る・条件を変える・取り消すたびに（UI-HIST-D1） */
export function load(): void {
  const word = $("wq").value.trim();
  free = !only && !word;
  if (free && $("wspan").value === "all") $("wspan").value = "30";
  const [kind, span] = [$("wkind").value, $("wspan").value];
  const by = [only && key(only), word, kind, span].join("\n");
  const codes = only ? [key(only)] : word ? hits(word).map(key) : null;
  state = "wait";
  will = "";
  listView.patch();
  // 合う商品が無ければ、裏側へ聞かない
  if (codes && !codes.length) {
    list.stop();
    got({ items: [], total_count: 0 }, by);
    return;
  }
  const group = kind === "etc" ? "registered" : (GROUP.get(kind) ?? null);
  const date_from = span === "all" ? null : since(+span);
  list.ask({ product_codes: codes, date_from, group, per_page: 200 }, (a) => {
    got(a, by);
  });
}
/** 見本だけの「売れた」と「返品・交換」は、字のまま送る（check/sample/hist.ts） */
const GROUP = new Map([
  ...Object.entries(WHAT).map(([k, v]) => [v, k]),
  ["売れた", "売れた"],
  ["back", "back"],
] as [string, StockHistoryGroup][]);
function got(a: Answer, by: string) {
  if ("why" in a) {
    lostWhy = a.why;
    show([], "lost");
    return;
  }
  const { total_count: n } = a;
  const v = a.items.map(toRow);
  will = `${n.toLocaleString("ja-JP")}件${n > 200 ? "（新しい200件を表示しています）" : ""}`;
  if (!face) {
    const was = S.wpick;
    // 同じ条件で消えていたら、ほかの記録を黙って見せない（UI-HIST-D5）
    S.wpick = v.find((e) => sameRow(e, was)) ?? (was && by === shownBy ? was : (v.at(0) ?? null));
    if (!was || !S.wpick || !sameRow(was, S.wpick)) denied = "";
    turned = Date.now();
  }
  shownBy = by;
  show(v, "ok");
}

/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement) {
  only = t.dataset.name ? S.pick : null; // 同じ名の商品が在るので、名では引かない
  $("wq").value = t.dataset.name ?? "";
  $("wkind").value = "";
  $("wspan").value = only ? "all" : "30";
  S.wpick = null;
  load();
  into($("wq")); // 次に読む番号で置き換わる
}
/** 取り消した後に、今の在庫を読めていない */
const unread = () => !!face && face.b === null;
/** 画面を離れるとき。読んだ物は全部捨て、選んだ記録と条件だけを残す。戻った直後に、前の一覧と在庫を見せない（UI-HIST-D3）。
 *  在庫を読めないままなら、ほかの画面に前の数を残さない（UI-HIST-D6） */
export function leave() {
  list.stop();
  if (unread()) window.location.reload();
  face = null;
  denied = bad = will = "";
  show([], "wait");
}

const Day = ({ t }: { t: string }) => {
  const [y, d] = t.includes("年") ? [t.slice(0, 5), t.slice(5)] : ["", t];
  return (
    <>
      {y}
      {y && <br />}
      {d}
    </>
  );
};
const Row = ({ e, k }: { e: Happened; k: number }) => (
  <tr
    data-k={k}
    className={`${rows.at(k + 1)?.day !== e.day ? "end" : ""} ${!face && sameRow(e, S.wpick) ? "cur" : ""}`}
  >
    <td>{k && rows[k - 1].day === e.day ? "" : <Day t={e.day} />}</td>
    <td className="opt">{e.at}</td>
    <td>
      <button className="pick" style={{ fontSize: 18 }}>
        {e.i.name}
      </button>
    </td>
    <td>{e.what}</td>
    <td className="num">
      <b>{e.n === null ? "—" : sign(e.n)}</b>
    </td>
    <td className="num last">{e.after}</td>
  </tr>
);
/** 一覧の行の代わりに出す文とボタン */
const Say = ({ t, act, children }: { t: string; act?: string; children?: string }) => (
  <tr>
    <td colSpan={6}>
      {t}
      {act && (
        <button
          type="button"
          className="backl"
          data-act={act}
          style={{ display: "inline", padding: "0 12px" }}
        >
          {children}
        </button>
      )}
    </td>
  </tr>
);
function None() {
  if (state === "slow") return <Say t="読み込み中です" />;
  if (state === "lost")
    return (
      <Say t={`履歴を読み込めませんでした。${lostWhy}`} act="wagain">
        もう一度試す
      </Say>
    );
  if (!only && !free && !hits($("wq").value).length) return <Say t={noHit("wq", "商品")} />;
  const span = $("wspan").value;
  return (
    <Say
      t={`${SPAN[span] ?? ""}記録はありません。`}
      act={free || span === "all" ? undefined : "wall"}
    >
      すべての期間で見る
    </Say>
  );
}
function listClick(ev: MouseEvent) {
  const act = dataOf(ev)?.act;
  if (act) {
    if (act === "wall") $("wspan").value = "all";
    $("wspan").focus(); // 押したボタンは無くなる
    load();
    return;
  }
  const k = dataOf(ev, "tr")?.k;
  if (k === undefined || !shownBy) return;
  if (unread()) {
    window.location.reload();
    return;
  }
  S.wpick = rows[+k];
  face = null;
  denied = bad = "";
  turned = 0; // 左の押しで替わったので、右の面の押しは、すぐ受ける
  listView.redraw();
  paneView.redraw();
  focusIn("wpane", "h2");
}
function Rows() {
  const n = listView.useKey();
  return (
    <List id="wlist" onClick={listClick}>
      <Fragment key={n}>
        {rows.map((e, k) => (
          <Row e={e} k={k} key={k} />
        ))}
        {n > 0 && !rows.length && state !== "wait" && <None />}
      </Fragment>
    </List>
  );
}

// ---- 右の面
const Fix = ({ e }: { e: Happened }) =>
  FIX[e.group] && (
    <p>{`${FIX[e.group]}在庫数が違うときは、商品の「在庫数を直す」で入力してください。`}</p>
  );
/** この記録を取り消せる。ばらした記録は、見本だけ */
const own = (e: Happened) =>
  undoable(e) || (e.record !== null && e.group === "transferred" && on("all"));
function One({ e }: { e: Happened }) {
  const { i, n } = e;
  const unit = (v: Qty) => `${v}${i.unit}`;
  return (
    <>
      <p className="quiet">{`${e.day}${e.at ? ` ${e.at}` : ""}　${e.what}`}</p>
      {e.late && <p className="quiet">{e.late}</p>}
      <p className="label">その後の在庫</p>
      <p className="big">
        {e.after}
        <small>{i.unit}</small>
      </p>
      <Slim
        rows={[
          ["今の在庫", unit(stock(i))],
          ...(n === null ? [] : [["増減", unit(sign(n))] as [string, string]]),
          ...numbers(i),
          ...(e.b
            ? ([
                ["会計の番号", e.b.no],
                ["支払い", e.b.pay],
              ] as [string, string][])
            : []),
          ...(e.d ? [["仕入れ先", e.d.house] as [string, string]] : []),
          ...(e.ms ?? [])
            .filter(([x]) => x !== i)
            .map(([x, m]): [string, string] => [x.name, `${sign(m.n)}${x.unit}`]),
        ]}
      />
      <Fix e={e} />
      <div className="ask">
        {e.b && (
          <Btn act="wbill" cls="sub2">
            この会計を見る
          </Btn>
        )}
        {(e.d ?? (e.group === "received" && e.record !== null)) && (
          <Btn act="wbox" cls="sub2">
            この仕入れを見る
          </Btn>
        )}
        <Btn act="witem" cls="sub2">
          この商品を見る
        </Btn>
        {own(e) && (
          <Btn act="wcancel" cls="undo drop">
            この記録を取り消す
          </Btn>
        )}
      </div>
    </>
  );
}
/** 記録の表を出さない面の番号。一覧に、同じ名の別の商品だけが見えていることがある */
const No = ({ i }: { i: Item }) => {
  const v = numbers(i);
  return v.length > 0 && <Slim rows={v} />;
};
/** 取り消した後と、入れ直した後 */
function After({ f }: { f: Face }) {
  const { i, a, b, lost } = f;
  const cls = useMark(!!bad, "bad");
  return (
    <>
      <p className="quiet">{i.name}</p>
      <No i={i} />
      <p className="label">店の在庫</p>
      {b === null ? (
        <>
          <p>今の在庫を読み込めませんでした</p>
          <div className="ask">
            <Btn act="wseen" cls="sub2">
              もう一度試す
            </Btn>
          </div>
        </>
      ) : (
        <>
          <p className="big">
            {b}
            <small>{i.unit}</small>
          </p>
          {a === b && f.stay && <p>{f.stay}</p>}
          {i.range && <p>棚の数を「在庫数を直す」で入力してください。</p>}
        </>
      )}
      {lost && (
        <div className="ask">
          <strong>廃棄・破損数</strong>
          <div>
            <Stepper>
              <Field
                {...pickAll}
                cls={cls}
                data-redo=""
                data-u={i.unit}
                data-max={MAX_COUNT}
                inputMode="decimal"
                first={i.unit === "m" ? lost.whole / 100 : lost.whole}
                aria-label="廃棄・破損数"
              />
            </Stepper>
            {bad && <Err>{bad}</Err>}
          </div>
          <Btn act="wredo" cls="main">
            入れ直す
          </Btn>
        </div>
      )}
    </>
  );
}
function Body() {
  const n = paneView.useKey();
  const e = S.wpick;
  if (!n || (!face && state !== "ok" && !rows.length)) return null; // まだ、見せる物を読めていない
  const head = face?.title ?? e?.i.name ?? "記録がありません";
  return (
    <Fragment key={n}>
      <H2>{head}</H2>
      {denied && <Err>{denied}</Err>}
      {face ? (
        <After f={face} />
      ) : (
        e &&
        (rows.some((x) => sameRow(x, e)) ? (
          <One e={e} />
        ) : (
          <>
            <No i={e.i} />
            <p>この記録は、今の一覧にありません。</p>
          </>
        ))
      )}
    </Fragment>
  );
}

// ---- 取り消す・入れ直す（UI-HIST-D6）
/** 書けた。次の記録は選ばない。続けて押した 2 回目が、それを取り消すため */
function wrote(f: Omit<Face, "b">, now: Partial<Item> | null) {
  if (now) saveItem(f.i, now);
  face = { ...f, b: now && stock(f.i) };
  S.wpick = null;
  S.back = null;
  denied = bad = "";
  shownBy = ""; // 出しているのは、書く前の一覧。読み終えるまで、行を選ばせない（UI-HIST-D3）
  paint();
  load();
  paneView.redraw();
  focusIn("wpane", "h2");
  turned = Date.now();
}
function deny(why: string) {
  denied = why;
  paneView.patch();
  focusIn("wpane", "h2");
  turned = Date.now();
}
/** 断られた時。取り消す前に在庫を読んで断られた時も同じ */
const refusedFor = (i: Item) => (why: string) => {
  send<Partial<Item>>({
    read: true,
    ask: () => askNow(i),
    done: (now) => {
      saveItem(i, now);
      load();
      deny(why);
    },
    refused: () => undefined,
  });
};
function cancel({ i, n, after, group, what, record }: Happened) {
  const id = record ?? 0;
  const loss = group === "disposed";
  const amount = `${Math.abs(n ?? after)}${i.unit}`;
  const f = {
    ...{ i, a: stock(i) },
    title: loss ? `${what}の${amount}を取り消しました` : `${what}記録（${amount}）を取り消しました`,
    stay: `${loss ? "この後に数えた記録があるため、" : ""}在庫は変わりません。`,
  };
  const job: Pick<Job<{ v: unknown; now: Partial<Item> | null }>, "ask" | "look"> = loss
    ? unlossJob(i, id, peek)
    : { ask: () => askUncount(i, id, peek) };
  send<{ v: unknown; now: Partial<Item> | null }>({
    ...job,
    what: i.name,
    done: ({ v, now }) => {
      forget(i, "stock");
      wrote({ ...f, lost: loss ? (v as Lost) : undefined }, now);
    },
    refused: refusedFor(i),
  });
}
function redo({ i, b, lost }: Face) {
  const box = $("wpane").querySelector<HTMLInputElement>("[data-redo]");
  if (!box || !lost) return;
  const { n, whole, why } = typedIn(box);
  bad = why || (n ? "" : "数を入力してください");
  if (bad) {
    paneView.patch();
    into(box);
    return;
  }
  const title = `${WHAT.disposed}の${String(n)}${i.unit}を入れ直しました`;
  send<{ now: Partial<Item> | null }>({
    what: i.name,
    ask: askLoss(i, { ...lost, whole }, peek),
    done: ({ now }) => {
      wrote({ i, title, a: b, stay: "" }, now);
    },
    refused: deny,
  });
}
/** 書けた後に読めなかった在庫を、もう一度読む */
function seen(f: Face) {
  send<Partial<Item>>({
    ...{ read: true, what: f.i.name },
    ask: () => askItem(f.i),
    done: (now) => {
      saveItem(f.i, now);
      f.b = stock(f.i);
      paint();
      paneView.patch();
      focusIn("wpane", "h2");
      turned = Date.now();
    },
  });
}
function press(act: string | undefined, x: Happened, b: HTMLElement) {
  if (act === "wbox") {
    if (x.d) openBox(x.d);
    else if (x.record !== null) openRecord(x.record, "仕入れ");
  }
  if (act === "witem") {
    goTo(NAV("goods"), "in");
    if (x.i.gone) showGone();
    choose(x.i);
    turn();
  }
  if (act === "wbill" && x.b?.day) {
    goTo(NAV("sales"), "in");
    openDay(x.b.day);
    bchoose(x.b);
  }
  // 前の条件の記録を取り消さないように、今の条件の返事を出している間だけ受ける
  if (act === "wcancel" && state === "ok")
    askRecord(
      b,
      x,
      () => {
        cancel(x);
      },
      refusedFor(x.i),
    );
}
const Detail = () => (
  <Pane
    id="wpane"
    aria-label="選んでいる記録"
    onClick={(ev) => {
      if (soon(ev, turned)) return;
      const act = dataOf(ev)?.act;
      if (act === "wredo" && face) redo(face);
      else if (act === "wseen" && face) seen(face);
      else if (S.wpick) press(act, S.wpick, ev.target as HTMLElement);
    }}
    onInput={(ev) => {
      bad = typedIn(ev.target as HTMLInputElement).why;
      paneView.patch();
    }}
    onKeyDown={(ev) => {
      if (
        ev.key !== "Enter" ||
        ev.nativeEvent.isComposing ||
        !(ev.target as Element).matches("input")
      )
        return;
      ev.preventDefault();
      focusIn("wpane", "[data-act=wredo]");
    }}
  >
    <Body />
  </Pane>
);
function Will() {
  listView.useKey();
  return <p id="wwill">{will}</p>;
}
function All() {
  listView.useKey();
  return (
    <option value="all" disabled={free}>
      すべての期間
    </option>
  );
}
export const Hist = () => (
  <main id="hist" className="split" hidden>
    <div className="left">
      <div className="find two2">
        <SearchBox
          id="wq"
          autoComplete="off"
          placeholder="商品を探す（名前、色、番号）"
          aria-label="商品を探す"
          onInput={() => {
            only = null;
            load();
          }}
          onKeyDown={(ev) => {
            if (ev.key === "Enter" && !ev.nativeEvent.isComposing) ev.currentTarget.select(); // 次に読む番号で置き換わる
          }}
        />
        <select id="wkind" aria-label="何があったか" onChange={load}>
          <option value="">すべて</option>
          {KINDS.map((k) => (
            <option key={k}>{k}</option>
          ))}
          {on("sales") && <option value="back">返品・交換</option>}
          <option value="etc">そのほか</option>
        </select>
        <select id="wspan" aria-label="期間" onChange={load}>
          <option value="30">30日</option>
          <option value="7">7日</option>
          <option value="1">今日</option>
          <All />
        </select>
      </div>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="w1" />
            <col className="w2 opt" />
            <col />
            <col className="w4" />
            <col className="w5" />
            <col className="w6" />
          </colgroup>
          <thead>
            <tr>
              <th>日</th>
              <th className="opt">時刻</th>
              <th>商品</th>
              <th>何があったか</th>
              <th className="num">増減</th>
              <th className="num last">その後の在庫</th>
            </tr>
          </thead>
          <Rows />
        </table>
      </div>
    </div>
    <Detail />
    <footer>
      <Will />
      {on("sheet") && (
        <button
          id="wpaper"
          onClick={() => {
            openSheet("hist");
          }}
        >
          仕入れと廃棄の紙を見る
        </button>
      )}
    </footer>
  </main>
);
