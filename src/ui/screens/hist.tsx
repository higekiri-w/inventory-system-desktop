// 在庫の履歴（#hist）。今の在庫から 1 つずつさかのぼって、その時の在庫を出す
import { Fragment } from "react";
import { deliveries } from "../data/box";
import { all, msOf, prod, unmove } from "../data/goods";
import { days } from "../data/sales";
import type { Happened } from "../data/types";
import { openBox, paint } from "../box";
import { Btn, H2, List, Pair, Pane, SearchBox, Slim, dataOf, view } from "../parts";
import { $, BNAME, NAV, R2, dkey, focusIn, have, lword, plain, sign } from "../shared";
import { S, type State } from "../state";
import { choose, showGone } from "./goods";
import { bchoose, openDay } from "./sales";
import { openSheet } from "./sheet";
import { goTo } from "./shell";

const KINDS = ["売れた", "仕入れた", "廃棄・破損", "ばらした", "数を直した", "棚卸しで数えた"];
type Seed = Omit<Happened, "before" | "after">;
const oldMoves: Seed[] = deliveries
  .filter((d) => d.day !== "12月22日")
  .flatMap((d) =>
    d.lines
      .filter((l) => l.put)
      .map((l) => ({ i: l.i, day: d.day, at: "", kind: "仕入れた", n: l.put, d })),
  );
S.wpick = null;
let rows: Happened[] = []; // 一覧に出している行
let will = "";
const histView = view();

export function events(): Happened[] {
  const out: Seed[] = [];
  for (const i of all())
    for (const m of i.moves) {
      const [day, ...t] = m.w.split(" ");
      if (/^(今日|12月(19|2[0-2])日)$/.test(day))
        out.push({
          i,
          day: day === "今日" ? "12月22日" : day,
          at: "",
          kind: t.join(" "),
          n: m.got ?? m.n,
          m,
        });
    }
  for (const x of days.filter((y) => y.y === 2026 && y.m * 100 + y.d >= 1123))
    for (const b of x.bills.filter((y) => !y.ask).reverse())
      for (const l of b.lines) {
        const i = prod(l.name);
        if (i)
          out.push({
            i,
            day: `${x.m}月${x.d}日`,
            at: b.when,
            kind: b.kind ? `${BNAME[b.kind]}で${lword(b, l)}` : "売れた",
            n: -l.n,
            b,
          });
      }
  out.push(...oldMoves.filter((o) => o.d && deliveries.includes(o.d)));
  const now = new Map(all().map((i) => [i, have(i)]));
  return out
    .map((e, k) => ({ ...e, k }))
    .sort(
      (a, b) =>
        dkey(b.day) - dkey(a.day) ||
        Number(b.at === "") - Number(a.at === "") ||
        (b.at > a.at ? 1 : b.at < a.at ? -1 : a.k - b.k),
    )
    .map((e) => {
      const after = now.get(e.i) ?? NaN;
      const before = R2(after - (e.m?.n ?? e.n));
      now.set(e.i, before);
      return { ...e, after, before };
    });
}
const same = (a: Happened, b: State["wpick"]) =>
  a.i === b?.i && a.m === b.m && a.b === b.b && a.d === b.d;
const back = (kind: string) => /^(返品|交換)/.test(kind);
function found() {
  const words = plain($("wq").value).split(/\s+/).filter(Boolean);
  const k = $("wkind").value;
  const from = { 1: 1222, 7: 1216, 30: 1123 }[$("wspan").value] ?? NaN;
  return events().filter(
    (e) =>
      dkey(e.day) >= from &&
      words.every((x) => plain(`${e.i.name} ${e.i.no}`).includes(x)) &&
      (!k ||
        (k === "back"
          ? back(e.kind)
          : k === "etc"
            ? !KINDS.includes(e.kind) && !back(e.kind)
            : e.kind === k)),
  );
}
export function wpaint() {
  const f = found();
  rows = f.slice(0, 200);
  S.wpick = rows.find((e) => same(e, S.wpick)) ?? rows.at(0) ?? null;
  will = `${f.length}件${f.length > 200 ? "（新しい200件を出しています）" : ""}`;
  histView.redraw();
}
const pick = () => S.wpick as Happened | null;

/** バックアップから戻した後。選んでいた記録を外す */
export const forget = () => {
  S.wpick = null;
};
/** この画面へ移ってきたとき */
export function arrive(t: HTMLElement) {
  $("wq").value = t.dataset.name ?? "";
  $("wkind").value = "";
  $("wspan").value = "30";
  S.wpick = null;
  wpaint();
  $("wq").focus();
}

const Row = ({ e, k }: { e: Happened; k: number }) => (
  <tr
    data-k={k}
    className={`${rows.at(k + 1)?.day !== e.day ? "end" : ""} ${e === S.wpick ? "cur" : ""}`}
  >
    <td>{k && rows[k - 1].day === e.day ? "" : e.day}</td>
    <td className="opt">{e.at}</td>
    <td>
      <button className="pick" style={{ fontSize: 18 }}>
        {e.i.name}
      </button>
    </td>
    <td>{e.kind}</td>
    <td className="num">
      <b>{sign(e.n)}</b>
    </td>
    <td className="num last">{e.after}</td>
  </tr>
);
function Rows() {
  const n = histView.useKey();
  return (
    <List
      id="wlist"
      onClick={(ev) => {
        const k = dataOf(ev, "tr")?.k;
        if (k === undefined) return;
        S.wpick = found()[+k];
        wpaint();
        focusIn("wpane", "h2");
      }}
    >
      <Fragment key={n}>
        {rows.map((e, k) => (
          <Row e={e} k={k} key={k} />
        ))}
        {n > 0 && !rows.length && (
          <tr>
            <td colSpan={6}>見つかりません。</td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}
function One({ e }: { e: Happened }) {
  const own = e.m && ["廃棄・破損", "ばらした", "数を直した"].includes(e.kind);
  return (
    <>
      <H2>{e.i.name}</H2>
      <p className="quiet">{`${e.day}${e.at ? ` ${e.at}` : ""}　${e.kind}`}</p>
      <p className="label">店の在庫</p>
      <p className="big">
        {e.before === e.after ? e.before : <Pair a={e.before} b={e.after} before="前" after="後" />}
        <small>{e.i.unit}</small>
      </p>
      {e.b ? (
        <Slim
          rows={[
            ["会計の番号", e.b.no],
            ["支払い", e.b.pay],
          ]}
        />
      ) : e.d ? (
        <Slim rows={[["仕入れ先", e.d.house]]} />
      ) : (
        e.m?.ms && (
          <Slim
            rows={e.m.ms
              .filter(([i]) => i !== e.i)
              .map(([i, m]) => [i.name, `${sign(m.n)}${i.unit}`])}
          />
        )
      )}
      <div className="ask">
        {e.b ? (
          <Btn act="wbill" cls="sub2">
            この会計を見る
          </Btn>
        ) : (
          e.d && (
            <Btn act="wbox" cls="sub2">
              この仕入れを見る
            </Btn>
          )
        )}
        <Btn act="witem" cls="sub2">
          この商品を見る
        </Btn>
        {own && (
          <Btn act="wcancel" cls="undo">
            この記録を取り消す
          </Btn>
        )}
      </div>
    </>
  );
}
function press(act: string | undefined, x: Happened) {
  if (act === "wbox" && x.d) openBox(x.d);
  if (act === "witem") {
    goTo(NAV("goods"), "in");
    if (x.i.gone) showGone();
    choose(x.i);
  }
  if (act === "wbill" && x.b?.day) {
    goTo(NAV("sales"), "in");
    openDay(x.b.day);
    bchoose(x.b);
  }
  if (act === "wcancel" && x.m) {
    unmove(msOf(x.i, x.m));
    S.wpick = null;
    S.back = null;
    paint();
    wpaint();
    will = `${x.i.name}の${x.kind}を取り消しました。`;
    histView.patch();
    focusIn("wpane", "h2");
  }
}
function Detail() {
  const n = histView.useKey();
  const e = pick();
  return (
    <Pane
      id="wpane"
      aria-label="選んでいる記録"
      onClick={(ev) => {
        const x = pick();
        if (x) press(dataOf(ev)?.act, x);
      }}
    >
      {n > 0 && <Fragment key={n}>{e ? <One e={e} /> : <H2>記録がありません</H2>}</Fragment>}
    </Pane>
  );
}
function Will() {
  histView.useKey();
  return <p id="wwill">{will}</p>;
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
          onInput={wpaint}
        />
        <select id="wkind" aria-label="何があったか" onChange={wpaint}>
          <option value="">すべて</option>
          {KINDS.map((k) => (
            <option key={k}>{k}</option>
          ))}
          <option value="back">返品・交換</option>
          <option value="etc">そのほか</option>
        </select>
        <select id="wspan" aria-label="期間" onChange={wpaint}>
          <option value="30">30日</option>
          <option value="7">7日</option>
          <option value="1">今日</option>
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
      <button
        id="wpaper"
        onClick={() => {
          openSheet("hist");
        }}
      >
        仕入れと廃棄の紙を見る
      </button>
    </footer>
  </main>
);
