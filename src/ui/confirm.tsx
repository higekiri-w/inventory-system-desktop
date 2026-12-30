// 確認の窓（#cdlg）。まとめて動かすボタンを押すと先に出て、窓のボタンを押したときだけ元の処理へ通す。
// 保存する一覧と、止める条件は data/ が決める。ここは受けて見せるだけ。中身は画面ごとの …Win() が作り、null なら窓を出さない
import { Fragment, type MouseEvent, type ReactNode } from "react";
import { askAfter, nameOf } from "./data/goods";
import { counted, dayOf } from "./data/hist";
import { send, type Job, type Reply } from "./data/send";
import type { Answer, Change, Happened, Stop } from "./data/types";
import { view } from "./parts";
import { $, dlgopen } from "./shared";
import { S } from "./state";
import { UNDO } from "./words";

/** 2 つから選ぶ問い。v が無い間は、決められない */
interface Ask {
  text: string;
  yes: string;
  no: string;
  v?: Answer;
  set: (v: Answer) => void;
  /** 答えの後に添える文 */
  say?: string;
}
/** 数と、小さく添える単位 */
type Cell = string | number | [n: string | number, unit: string];
export interface Row {
  /** 答えを付ける相手 */
  who: object;
  name: string;
  /** 番号。替わると「合っている」が外れる */
  no: string;
  c: Cell[];
  part?: string;
  ask?: Ask;
  /** 間違いらしい所。「合っている」を押すまで決められない */
  stop?: Stop;
  /** 止めずに知らせること */
  why?: string[];
}
export interface Win<L extends Change[] = Change[]> {
  /** 保存する物の全部 */
  list: L;
  title: string;
  from?: string;
  go: string;
  sums: [string, string][];
  ask?: Ask;
  told?: string;
  /** 残ることの知らせ */
  note?: string;
  /** 見出し・幅・class。1 つ目は商品の名 */
  heads: [string, number?, string?][];
  rows: Row[];
}
/** 数と、小さく添える単位 */
const show = (x: Cell): ReactNode =>
  Array.isArray(x) ? (
    <>
      {x[0]}
      <small className="u">{x[1]}</small>
    </>
  ) : (
    x
  );
/** 窓に並べる順のまとまり。初めの 2 つは、確かめる商品とお知らせのある商品 */
const partsOf = ({ rows }: Win): [string, Row[]][] => {
  const top = rows.filter((r) => r.ask ?? r.stop);
  const news = rows.filter((r) => !top.includes(r) && r.why?.length);
  const rest = rows.filter((r) => !top.includes(r) && !news.includes(r));
  return [
    ["確かめる商品", top],
    ["お知らせのある商品", news],
    ...[...new Set(rest.map((r) => r.part ?? "ほかの商品"))].map((p): [string, Row[]] => [
      p,
      rest.filter((r) => (r.part ?? "ほかの商品") === p),
    ]),
  ];
};
/** 決めた後に出す表（Table へ渡す）。窓で見せた行と値を、窓の順のまま、変える前に取っておく */
export interface Kept {
  heads: string[];
  rows: [string, ...ReactNode[]][];
}
export const kept = (w: Win, ...cols: string[]): Kept => ({
  heads: ["商品", ...cols],
  rows: partsOf(w)
    .flatMap(([, v]) => v)
    .map((r) => [r.name, ...cols.map((t) => show(r.c[w.heads.findIndex((h) => h[0] === t) - 1]))]),
});
export const PRICES: Win["heads"] = [
  ["商品"],
  ["今の売価", 122, "num was"],
  ["新しい売価", 122, "num aft"],
  ["今の原価", 122, "num was"],
  ["新しい原価", 122, "num"],
];

/** 「合っている」を押した相手と、確かめた商品と値 */
const marks = new Map<object, string>();
/** 決めた後。前の「合っている」を使わない */
const forget = () => {
  marks.clear();
};

const winView = view();
let win: Win | null = null;
let make: () => Win | null = () => null;
let from: HTMLElement | null = null; // 窓を出したボタン
let decide: (() => void) | null = null; // 決めた一覧を送る。まだつないでいないボタンでは null
let opened = 0;
let sure = ""; // 決めた一覧。元の処理へ通す間だけ持つ

const text = (w: Win | null) =>
  JSON.stringify(w?.list, (k, v: unknown) => (k === "who" ? undefined : v));
const okAt = (r: Row) => JSON.stringify([r.no, r.name, r.stop]);
const passed = (r: Row) => marks.get(r.who) === okAt(r);
/** 残っている物の数。stops は、そのうち「合っている」を押していない数。決めるボタンも、もう一度保存も、これが 0 でなければ通さない */
const leftOf = (w: Win) => {
  const stops = w.rows.filter((r) => r.stop && !passed(r)).length;
  const asks = [w.ask, ...w.rows.map((r) => r.ask)].filter((a) => a && !a.v).length;
  return { stops, need: stops + asks };
};

/** 窓を出す。出さずに通すときは false。job は、決めた窓から要求を作る（UI-WRITE-D10） */
export function confirm<L extends Change[], T>(
  b: HTMLElement,
  of: () => Win<L> | null,
  job?: (w: Win<L>) => Job<T>,
): boolean {
  let w = sure ? null : of();
  if (!w) return false;
  [win, from] = [w, b];
  make = () => (w = of()); // 答えるたびに作り直した窓を、そのまま job へ渡す
  decide = job
    ? () => {
        if (!w) return;
        const { done, ...j } = job(w);
        send({
          ...j,
          done: (v: T, last) => {
            forget();
            done(v, last);
          },
        });
      }
    : null;
  winView.redraw();
  dlgopen("cdlg", true);
  $("clst").scrollTop = 0;
  opened = Date.now();
  $("cdlgt").focus();
  return true;
}
/** 元のボタンの処理へ通す */
function pass(b: HTMLElement, was: string) {
  sure = was;
  try {
    b.click();
  } finally {
    sure = "";
  }
  if (!S.lostBy) forget();
}
/** 保存に失敗したときの、もう一度保存。一覧が決めたときと同じで、残りも無ければ、窓を出さずに通す。
 *  決めた操作がもう画面に無ければ（別の操作に替わったか、対象が 0 になった）、何もしない */
export function retry(b: HTMLElement): () => void {
  const was = sure;
  const of = make;
  // 窓を出さない保存は、一覧が無いので、何をどうする操作かで比べる。打ち替えた値は、そのまま保存する
  const work = () => [S.pick, S.job?.type, !!S.split, S.redit, S.closing];
  const did = work();
  return () => {
    if (!was) {
      if (!b.hidden && work().every((x, k) => x === did[k])) b.click();
      return;
    }
    const w = of();
    if (!w) return;
    if (was === text(w) && !leftOf(w).need) pass(b, was);
    else if (!b.closest("[hidden]")) b.click();
  };
}
/** 元のボタンの二度押しで、窓のボタンまで押さない。焦点も移さない */
const early = (e: MouseEvent) => {
  if (Date.now() - opened >= 500) return;
  e.preventDefault();
  e.stopPropagation();
};
/** 答えると描き直し、同じボタンへ焦点を戻す */
function answered(css: string, set: () => void) {
  set();
  win = make();
  winView.redraw();
  $("cdlg").querySelector<HTMLElement>(css)?.focus({ preventScroll: true });
}

/** by は、画面に出ている問いの id。読み上げの名にする */
const Two = ({ ask, q, by }: { ask: Ask; q: string | number; by: string }) => (
  <span className="seg" role="group" aria-labelledby={by}>
    {(["yes", "no"] as const).map((x) => (
      <button
        type="button"
        data-q={q}
        data-v={x}
        aria-pressed={ask.v === x}
        key={x}
        onClick={() => {
          answered(`[data-q="${q}"][data-v="${x}"]`, () => {
            ask.set(x);
          });
        }}
      >
        {ask[x]}
      </button>
    ))}
  </span>
);
const Must = ({
  on,
  text: t,
  id,
  children,
}: {
  on: boolean;
  text: string;
  id?: string;
  children: ReactNode;
}) => (
  <span className={on ? "" : "need"}>
    <b id={id}>{t}</b>
    <br />
    {children}
  </span>
);
function Why({ r, k }: { r: Row; k: number }) {
  const on = passed(r);
  const all: ReactNode[] = [
    r.stop && (
      <Must on={on} text={r.stop.why}>
        <span className="seg one">
          <button
            type="button"
            data-ok={k}
            aria-pressed={on}
            aria-label={`${r.name}は、合っている`}
            onClick={() => {
              answered(`[data-ok="${k}"]`, () => {
                if (on) marks.delete(r.who);
                else marks.set(r.who, okAt(r));
              });
            }}
          >
            {on ? "✓ 合っている" : "合っている"}
          </button>
        </span>
      </Must>
    ),
    r.ask && (
      <Must on={!!r.ask.v} text={r.ask.text} id={`cq${k}`}>
        <Two ask={r.ask} q={k} by={`cn${k} cq${k}`} />
      </Must>
    ),
    r.ask?.say,
    ...(r.why ?? []),
  ].filter(Boolean);
  return (
    <td className="why">
      {all.map((x, n) => (
        <Fragment key={n}>
          {n > 0 && <br />}
          {x}
        </Fragment>
      ))}
    </td>
  );
}
function Body({ w, n }: { w: Win; n: number }) {
  const { rows } = w;
  const unit = rows.length < w.list.length ? "行" : "商品"; // 色違いをまとめた行があれば、行で数える
  const parts = partsOf(w);
  const [[, top], [, news]] = parts;
  const has = top.length + news.length > 0;
  const heads: Win["heads"] = has
    ? [...w.heads, [top.length ? "確かめること" : "お知らせ", 340, "why"]]
    : w.heads;
  const named = has || rows.some((r) => r.part);
  return (
    <table>
      <colgroup id="ccols">
        <Fragment key={n}>
          {heads.map(([t, width]) => (
            <col style={width ? { width } : undefined} key={t} />
          ))}
        </Fragment>
      </colgroup>
      <thead>
        <tr id="cheads">
          <Fragment key={n}>
            {heads.map(([t, , cls = ""]) => (
              <th className={cls} key={t}>
                {t}
              </th>
            ))}
          </Fragment>
        </tr>
      </thead>
      <tbody id="crows">
        <Fragment key={n}>
          {parts.map(
            ([t, v]) =>
              v.length > 0 && (
                <Fragment key={t}>
                  {named && (
                    <tr className="part">
                      <td colSpan={heads.length}>{`${t}　${v.length}${unit}`}</td>
                    </tr>
                  )}
                  {v.map((r) => (
                    <tr key={rows.indexOf(r)}>
                      <th scope="row" id={`cn${rows.indexOf(r)}`}>
                        {r.name}
                      </th>
                      {r.c.map((x, k) => (
                        <td className={w.heads[k + 1][2] ?? ""} key={k}>
                          {show(x)}
                        </td>
                      ))}
                      {has && <Why r={r} k={rows.indexOf(r)} />}
                    </tr>
                  ))}
                </Fragment>
              ),
          )}
        </Fragment>
      </tbody>
    </table>
  );
}
const NONE: Win = { list: [], title: "", go: "", sums: [], heads: [], rows: [] };
export function Confirm() {
  const n = winView.useKey();
  const w = win ?? NONE;
  const { ask } = w;
  const { stops, need } = leftOf(w);
  const plain = !w.rows.some((r) => r.ask ?? r.stop ?? r.why?.length);
  const cls = (on: boolean, name: string) => (win ? (on ? name : "") : undefined);
  return (
    <dialog
      id="cdlg"
      className={cls(plain, "slim")}
      aria-labelledby="cdlgt"
      onMouseDownCapture={early}
      onClickCapture={early}
    >
      <div className="chead">
        <h2 id="cdlgt" tabIndex={-1}>
          {w.title}
        </h2>
        <p id="cfrom">{w.from}</p>
      </div>
      <div id="csum">
        {w.sums.map(([t, x]) => (
          <div key={t}>
            <span>{t}</span>
            <b>{x}</b>
          </div>
        ))}
      </div>
      <div id="cyr" className={cls(!!ask && !ask.v, "need")} hidden={!ask && !w.told}>
        {ask && (
          <Fragment key={n}>
            <b id="cyq">{ask.text}</b>
            <Two ask={ask} q="year" by="cyq" />
            <span>{ask.say}</span>
          </Fragment>
        )}
        {w.told}
      </div>
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- 焦点が当たらないと、キーボードだけでは一覧を動かせない */}
      <div id="clst" tabIndex={0} role="region" aria-label="商品の一覧">
        <Body w={w} n={n} />
      </div>
      <div className="cfoot">
        <p id="cleft" role="status" className={cls(need > 0, "ng")}>
          {need
            ? `あと${need}${need > 9 ? "か所" : "つ"}${stops ? "確かめると、進めます" : "答えると、入れられます"}。`
            : w.note}
        </p>
        <button
          type="button"
          id="cstop"
          className="tlink2"
          onClick={() => {
            dlgopen("cdlg", false);
          }}
        >
          戻って直す
        </button>
        <button
          type="button"
          id="cgo"
          className="go"
          disabled={need > 0}
          onClick={() => {
            dlgopen("cdlg", false);
            if (decide) decide();
            else if (from) pass(from, text(win));
          }}
        >
          {w.go}
        </button>
      </div>
    </dialog>
  );
}

// ---- 取り消す前の小さいダイアログ（#adlg。UI-WRITE-D12）。1 つの記録か売価だけを見せて聞く
interface Question {
  title: string;
  /** 見出しと値。3 つ目が在れば、今と後 */
  rows: [name: string, now: string, after?: string][];
  go: () => void;
}
const smallView = view();
let small: Question | null = null;
let opener: HTMLElement | null = null; // 押した行かボタン
let outside = false; // ダイアログの外で押し始めた
/** b は、押した行かボタン。閉じたら、そこへ焦点を戻す */
export function ask(b: HTMLElement, w: Question) {
  [small, opener, outside] = [w, b, false];
  smallView.redraw();
  b.focus(); // 読む間に外れている。Esc で browser が閉じた時も、ここへ戻る
  dlgopen("adlg", true);
  opened = Date.now();
  $("adlgt").focus();
}
/** 在庫の記録 1 つを取り消す前に聞く。今と後の在庫を先に読み、断られたら、聞かずに refused へ渡す。read は、読む前に断る所が在る時だけ */
export function askRecord(
  b: HTMLElement,
  e: Happened,
  go: () => void,
  refused: (why: string) => void,
  read: () => Promise<Reply<[string, string]>> = () => askAfter(e),
) {
  const n = e.n === null ? counted(e).join("") : `${Math.abs(e.n)}${e.i.unit}`;
  send<[string, string]>({
    ...{ read: true, what: e.i.name, ask: read, refused },
    done: ([now, after]) => {
      ask(b, {
        title: UNDO.record[e.group] ?? "",
        rows: [
          [UNDO.item, nameOf(e.i)],
          [UNDO.what, UNDO.line(dayOf(e), e.what, n)],
          now === after ? [UNDO.stock, UNDO.same] : [UNDO.stock, now, after],
          [UNDO.hist, UNDO.gone],
        ],
        go,
      });
    },
  });
}
/** やめる。何も送らない */
function shut() {
  dlgopen("adlg", false);
  opener?.focus();
}
/** 決めた。閉じてから送る */
function decided() {
  dlgopen("adlg", false);
  small?.go();
}
/** 全角の空きでだけ折る */
const Chunks = ({ text: t }: { text: string }) =>
  t.split("　").map((x, k) => (
    <Fragment key={k}>
      {k > 0 && "　"}
      <span className="nw">{x}</span>
    </Fragment>
  ));
const Line = ({ r: [name, now, after] }: { r: Question["rows"][number] }) => (
  <div>
    <dt>{name}</dt>
    {after === undefined ? (
      <dd className="all">{name === UNDO.what ? <Chunks text={now} /> : now}</dd>
    ) : (
      <>
        <dd className="nw">
          <span className="vh">{UNDO.now}</span>
          {now}
        </dd>
        <dd aria-hidden="true">→</dd>
        <dd className="aft">
          <span className="vh">{UNDO.after}</span>
          {after}
        </dd>
      </>
    )}
  </div>
);
export function Small() {
  const n = smallView.useKey();
  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/click-events-have-key-events -- 外を押して閉じる。キーボードは Esc
    <dialog
      id="adlg"
      aria-labelledby="adlgt"
      aria-describedby="arows"
      onMouseDownCapture={early}
      onClickCapture={early}
      onMouseDown={(e) => {
        outside = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (outside && e.target === e.currentTarget) shut();
      }}
      onCancel={(e) => {
        e.preventDefault();
        shut();
      }}
    >
      <div>
        <h2 id="adlgt" tabIndex={-1}>
          {small?.title}
        </h2>
        <dl id="arows">
          <Fragment key={n}>
            {small?.rows.map((r) => (
              <Line r={r} key={r[0]} />
            ))}
          </Fragment>
        </dl>
        <div className="afoot">
          <button type="button" id="astop" className="tlink2" onClick={shut}>
            {UNDO.close}
          </button>
          <button type="button" id="ago" className="tlink2 drop" onClick={decided}>
            {UNDO.go}
          </button>
        </div>
      </div>
    </dialog>
  );
}
