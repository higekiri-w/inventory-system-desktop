// バックアップ（#backup）。戻した後は、売上は自動で受け取り直し、仕入れや廃棄は、入れ直すかを 1 件ずつ店主が決める
import { Fragment } from "react";
import { forget as forgetBox, paint } from "../box";
import { forget as forgetMarks } from "../confirm";
import { deliveries, insertDelivery, removeDelivery, saveLine } from "../data/box";
import { addBackup, baks } from "../data/config";
import { everything, moveStock, msOf, saveItem, unmove } from "../data/goods";
import { settle, today } from "../data/sales";
import { forgetCount } from "../data/take";
import type { Backup as Bak, Item, Lost, Move } from "../data/types";
import { Ask, Btn, H2, List, Opt, Pane, Slim, Told, Undo, dataOf, mark, view } from "../parts";
import { R2, clock, dkey, focusIn, sign } from "../shared";
import { S } from "../state";
import { forget as forgetBulk } from "./bulk";
import { events, forget as forgetHist } from "./hist";
import { forget as forgetTake } from "./take";

S.upick = null;
S.uask = false;
S.usaid = "";
S.rl = null;
let time = "16時";
let keep = "3日";
let usb = false;
let cur = 0; // 戻した後の一覧で、選んでいる行
const backView = view();
const saidView = view(); // 決まりを選んだとき、下の帯だけを描く

export const rrest = (): number => (S.rl ?? []).filter((x) => !x.done).length;
export function upaint(): void {
  backView.redraw();
}
const show = () => {
  upaint();
  focusIn("upane", "h2");
};
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  if (S.rl && !rrest()) S.rl = null;
  S.upick = null;
  S.uask = false;
  S.usaid = "";
  show();
};

// ---- 戻す
const lateBy = (b: Bak) => (day: string) => dkey(day.replace("今日", "12月22日")) > dkey(b.day);
/** 戻すと消える記録の数。戻した後の一覧と同じ数え方で、仕入れは 1 件の仕入れごと、ばらしたのは 1 回ごと */
function lostOf(b: Bak) {
  const late = lateBy(b);
  const kinds = [
    ...deliveries.filter((d) => late(d.day)).map(() => "仕入れ"),
    ...events()
      .filter(
        (e) =>
          late(e.day) &&
          !(e.d && late(e.d.day)) &&
          !(e.m?.d && late(e.m.d.day)) &&
          !(e.m?.ms && e.m.ms[0][1] !== e.m),
      )
      .map((e) => (e.b ? "売れた" : e.kind === "仕入れた" ? "仕入れ" : e.kind)),
  ];
  return [...new Set(kinds)].map((k) => ({ k, n: kinds.filter((x) => x === k).length }));
}
/** 記録の 1 件を、在庫と仕入れから外す（-1）か、入れ直す（1） */
function swing(x: Lost, s: 1 | -1) {
  const { d, ms } = x;
  // 動きは新しい順に並ぶので、入れ直すときは古い順に当てる。
  // ponytail: 順が変わらないのは、1 回の「入れ直す」の中だけ。別々に入れ直した物は、入れ直した順になる。つなぐ PR で見本の復元ごと消す
  for (const [i, m] of s < 0 ? ms : [...ms].reverse()) {
    if (s < 0) unmove([[i, m]]);
    else moveStock(i, m);
    if (m.l && !d) {
      const { put, added } = m.l;
      saveLine(m.l, { put: R2(put + s * (m.got ?? 0)), added: R2(added + s * m.n) });
    }
  }
  if (!d) return;
  // 見本の初めから在庫に入っている分には、動きの記録が無い
  for (const l of d.lines) {
    const moved = ms.reduce((n, [, m]) => n + (m.l === l ? m.n : 0), 0);
    saveItem(l.i, { base: R2(l.i.base + s * (l.added - moved)) });
  }
  if (s < 0) removeDelivery(d);
  else insertDelivery(d);
}
/** 今日の在庫の動き。1 回の操作で動いた分は 1 件にまとめる */
function movedToday() {
  const seen = new Set<Move>();
  const out: { kind: string; m: Move; ms: [Item, Move][] }[] = [];
  for (const i of everything())
    for (const m of i.moves) {
      if (!m.w.startsWith("今日 ") || seen.has(m)) continue;
      const ms = msOf(i, m);
      for (const [, y] of ms) seen.add(y);
      out.push({ kind: m.w.slice(3), m, ms });
    }
  return out;
}
function restore(b: Bak) {
  const late = lateBy(b);
  for (const x of today.bills.filter((y) => y.answer)) settle(x, null); // 会計の答えは、売上の「確かめる」に戻る
  const mine = movedToday();
  const list: Lost[] = [
    ...deliveries
      .filter((d) => late(d.day))
      .map((d) => ({
        kind: "仕入れ",
        day: d.day,
        title: d.house,
        rows: d.lines.map((l): [string, string] => [
          l.i.name,
          l.arrived === null ? "—" : `${l.arrived}${l.i.unit}`,
        ]),
        d,
        ms: mine.filter((x) => x.m.d === d).flatMap((x) => x.ms),
      })),
    ...mine
      .filter((x) => !(x.m.d && late(x.m.d.day)) && !["売れた", "棚卸しで数えた"].includes(x.kind))
      .map(({ kind, ms }) => ({
        kind,
        day: "12月22日",
        title: ms[0][0].name,
        rows: ms.map(([i, m]): [string, string] => [i.name, `${sign(m.got ?? m.n)}${i.unit}`]),
        ms,
      })),
  ].sort((x, y) => dkey(y.day) - dkey(x.day));
  // 数えた商品は、棚卸しの「まだ」に戻る
  for (const x of mine.filter((y) => y.kind === "棚卸しで数えた")) unmove(x.ms);
  for (const i of everything()) if (i.count !== null && late(i.day)) forgetCount(i);
  forgetTake();
  forgetHist();
  S.back = S.result = null;
  for (const x of list) swing(x, -1);
  S.rl = list.length ? list : null;
  cur = 0;
  forgetMarks();
  forgetBox();
  forgetBulk();
}

// ---- 左の一覧
function Now() {
  const k = backView.useKey();
  const n = rrest();
  return (
    <p className="now" id="unow" role="status">
      {k > 0 &&
        (n ? (
          <Fragment key={k}>
            入れ直すか決める記録が<em>{n}</em>件あります。
          </Fragment>
        ) : S.rl ? (
          "全部決めました。"
        ) : baks.length ? (
          `最後は、${baks[0].day}の${baks[0].at}です。`
        ) : (
          "まだバックアップはありません。"
        ))}
    </p>
  );
}
function Cols() {
  const n = backView.useKey();
  return (
    <colgroup id="ucols">
      {n > 0 && (
        <Fragment key={n}>
          <col className={S.rl ? "r3" : "u1"} />
          {S.rl && <col className="r4" />}
          <col />
          <col className={S.rl ? "r5" : "u3"} />
        </Fragment>
      )}
    </colgroup>
  );
}
function Heads() {
  const n = backView.useKey();
  return (
    <tr id="uhead">
      {n > 0 && (
        <Fragment key={n}>
          {(S.rl ? ["日", "何を", "中身"] : ["いつ", "どうして"]).map((t) => (
            <th key={t}>{t}</th>
          ))}
          {S.rl ? <th className="word quiet">状態</th> : <th className="num last">大きさ</th>}
        </Fragment>
      )}
    </tr>
  );
}
const LostRow = ({ x, k }: { x: Lost; k: number }) => (
  <tr data-k={k} className={k === cur ? "end cur" : "end"}>
    <td>{x.day}</td>
    <td>{x.kind}</td>
    <td>
      <button className="pick">{x.title}</button>
    </td>
    <td className={x.done ? "word quiet" : "word"}>
      {x.done ? (x.done === "yes" ? "入れ直した" : "入れない") : mark("まだ")}
    </td>
  </tr>
);
const BakRow = ({ b, k }: { b: Bak; k: number }) => (
  <tr data-k={k} className={b === S.upick ? "end cur" : "end"}>
    <td>
      <button className="pick">{`${b.day} ${b.at}`}</button>
    </td>
    <td>{b.why}</td>
    <td className="num last">4.2MB</td>
  </tr>
);
function Rows() {
  const n = backView.useKey();
  return (
    <List
      id="ulist"
      onClick={(e) => {
        const k = dataOf(e, "tr")?.k;
        if (k === undefined) return;
        if (S.rl) cur = +k;
        else {
          S.upick = baks[+k];
          S.uask = false;
          S.usaid = "";
        }
        show();
      }}
    >
      {n > 0 && (
        <Fragment key={n}>
          {S.rl
            ? S.rl.map((x, k) => <LostRow x={x} k={k} key={k} />)
            : baks.map((b, k) => <BakRow b={b} k={k} key={k} />)}
        </Fragment>
      )}
    </List>
  );
}

// ---- 右の面
const Choice = ({
  id,
  label,
  now,
  list,
  set,
}: {
  id: string;
  label: string;
  now: string;
  list: string[];
  /** 選んだ物を残し、下の帯の文を返す */
  set: (v: string) => string;
}) => (
  <label>
    {label}
    <select
      id={id}
      onChange={(e) => {
        S.usaid = set(e.target.value);
        saidView.patch();
      }}
    >
      {list.map((x) => (
        <Opt on={x === now} key={x}>
          {x}
        </Opt>
      ))}
    </select>
  </label>
);
const Rules = () => (
  <>
    <H2>バックアップの決まり</H2>
    <Choice
      id="utime"
      label="毎日とる時刻"
      now={time}
      list={["12時", "15時", "16時"]}
      set={(v) => {
        time = v;
        return `毎日${v}にとります。`;
      }}
    />
    <Choice
      id="ukeep"
      label="残す日数"
      now={keep}
      list={["3日", "7日", "14日", "30日"]}
      set={(v) => {
        keep = v;
        return `${v}ぶん残します。`;
      }}
    />
    <Choice
      id="uusb"
      label="USBメモリにも写す"
      now={usb ? "写す" : "写さない"}
      list={["写さない", "写す"]}
      set={(v) => {
        usb = v === "写す";
        return usb ? "USBメモリを差すと、そこにも写します。" : "USBメモリには写しません。";
      }}
    />
    <p className="quiet" style={{ marginTop: 14 }}>
      ふだんは何もしなくても、このパソコンに残ります。
    </p>
    <p className="bare">
      <Btn act="ufail" cls="undo">
        見本：次の保存に失敗する
      </Btn>
    </p>
  </>
);
function Sure({ b }: { b: Bak }) {
  const lost = lostOf(b);
  return (
    <Ask title="この時点に戻しますか">
      <p>
        {`${lost.some((x) => x.k !== "売れた") ? "この後に入れた、次の記録は消えます。" : "消える記録はありません。"}今の内容は、戻す前に自動で残します。`}
      </p>
      {lost.length > 0 && (
        <Slim
          rows={lost.map(({ k, n }) => [k, `${n}件${k === "売れた" ? "（自動で戻る）" : ""}`])}
        />
      )}
      <Btn act="urun">{`${b.day}に戻す`}</Btn>
      <Btn act="ustop" cls="undo">
        やめる
      </Btn>
    </Ask>
  );
}
const One = ({ b }: { b: Bak }) => (
  <>
    <H2>{`${b.day} ${b.at}`}</H2>
    {S.uask ? (
      <Sure b={b} />
    ) : (
      <>
        <p className="quiet" style={{ marginTop: 8 }}>
          {b.why}
        </p>
        <div className="ask">
          <Btn act="uasks" cls="sub2">
            この時点に戻す
          </Btn>
          <Btn act="uclose" cls="undo">
            決まりを見る
          </Btn>
        </div>
      </>
    )}
  </>
);
const Redo = ({ x }: { x: Lost }) => (
  <>
    <H2>{x.title}</H2>
    <p className="quiet">{`${x.day}　${x.kind}`}</p>
    <Slim rows={x.rows} />
    {x.done ? (
      <Told text={x.done === "yes" ? "入れ直しました。" : "入れません。"}>
        <Undo act="rundo" />
      </Told>
    ) : (
      <Ask title="もう一度入れますか">
        <Btn act="ryes">入れ直す</Btn>
        <Btn act="rno">入れない</Btn>
      </Ask>
    )}
  </>
);
/** 入れ直すかを決めて、まだの記録へ進む */
function decide(list: Lost[], yes: boolean) {
  const x = list[cur];
  x.done = yes ? "yes" : "no";
  if (yes) swing(x, 1);
  S.usaid = "";
  const k = list.findIndex((y) => !y.done);
  if (k >= 0) cur = k;
  paint();
}
function undecide(x: Lost) {
  if (x.done === "yes") swing(x, -1);
  x.done = "";
  paint();
}
function press(act: string) {
  if (act === "uasks") S.uask = true;
  if (act === "ustop") S.uask = false;
  if (act === "uclose") S.upick = null;
  if (act === "urun" && S.upick) {
    const b = S.upick;
    addBackup(clock(), "戻す前の自動");
    S.upick = null;
    S.uask = false;
    S.usaid = `${b.day} ${b.at}に戻しました。売上は、レジから自動で受け取り直します。`;
    restore(b);
    paint();
  }
  if (S.rl && (act === "ryes" || act === "rno")) decide(S.rl, act === "ryes");
  if (S.rl && act === "rundo") undecide(S.rl[cur]);
  if (act === "ufail") {
    S.failNext = true;
    S.usaid = "次に保存すると、失敗します。";
  }
  show();
}
function Body() {
  if (S.rl) return <Redo x={S.rl[cur]} />;
  return S.upick ? <One b={S.upick} /> : <Rules />;
}
function Detail() {
  const n = backView.useKey();
  return (
    <Pane
      id="upane"
      aria-label="バックアップの決まりと、選んだ控え"
      onClick={(e) => {
        const act = dataOf(e)?.act;
        if (act) press(act);
      }}
    >
      {n > 0 && <Body key={n} />}
    </Pane>
  );
}

// ---- 下の帯
function Will() {
  backView.useKey();
  saidView.useKey();
  return <p id="uwill">{S.usaid}</p>;
}
/** 今すぐとる。戻した後の一覧では、バックアップの一覧へ戻る */
function go() {
  if (S.rl) {
    S.rl = null;
    S.usaid = "";
  } else {
    addBackup(clock(), "自分で");
    S.upick = null;
    S.uask = false;
    S.usaid = "バックアップをとりました。";
  }
  show();
}
function Go() {
  backView.useKey();
  return (
    <button id="ugo" hidden={rrest() > 0} onClick={go}>
      {S.rl ? "バックアップの一覧へ" : "今すぐバックアップ"}
    </button>
  );
}
export const Backup = () => (
  <main id="backup" className="split" hidden>
    <div className="left">
      <header>
        <Now />
      </header>
      <div className="sheet">
        <table>
          <Cols />
          <thead>
            <Heads />
          </thead>
          <Rows />
        </table>
      </div>
    </div>
    <Detail />
    <footer>
      <Will />
      <Go />
    </footer>
  </main>
);
