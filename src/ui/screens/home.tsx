// ホーム（#home）。途中のものを上から並べ、右に今日の店を出す。どの画面も、記録を変えたら summary() を呼ぶ
import { Fragment, type KeyboardEvent, type ReactNode } from "react";
import { boxfoot, dnow, ended, waits } from "../box";
import { deliveries } from "../data/box";
import { reg } from "../data/config";
import { all, clashes, onceReset, saveItem, untagged } from "../data/goods";
import { flush, onceDue, onceN, unsent } from "../data/price";
import { houses } from "../data/regist";
import { bills, days, daysLeft, past, sneed, today } from "../data/sales";
import { ICON, SearchBox, Svg, mark, view } from "../parts";
import { $, NAV, dname, focusIn, have, rtitle, rval, yen } from "../shared";
import { S } from "../state";
import { rrest } from "./backup";
import { kfull } from "./bulk";
import { isLow } from "./config";
import { ineeds, inowText, iready } from "./file";
import { lookUp, refind, setFind } from "./goods";
import { lrest, lrows } from "./link";
import { xrows, xsum } from "./reprice";
import { stale, stotal } from "./sales";
import { goTo, type Go } from "./shell";
import { takeNow } from "./take";

const homeView = view();
export function summary(): void {
  flush();
  boxfoot();
  homeView.redraw();
}
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  summary();
  $("hq").focus();
};

// ---- 途中のもの
interface Row {
  t: string;
  /** 名の横に小さく出す言葉 */
  sub?: string;
  p: ReactNode;
  /** 続ける先の画面。無ければ、その場で済む */
  go?: Go;
  data?: Record<`data-${string}`, string | number>;
  /** その場で済ませる操作。once はその目印 */
  once?: string;
  run?: () => void;
  word?: string;
  label?: string;
}
/** 出さない行は false */
type Rows = (Row | false)[];
/** 使い始めの日は、先に済ませることが並ぶ。済んだものから消える */
const firsts = (): Rows => [
  reg.state === "new" && {
    t: "レジ",
    p: "Squareにつなぐと、売上が自動で入ります。",
    go: "config",
    data: { "data-c": "reg" },
    word: "つなぐ",
  },
  !all().length && {
    t: "商品",
    p: "店の表をまるごと貼り付けて、登録できます。",
    go: "bulk",
    word: "入れる",
  },
  !houses.length && {
    t: "取引先",
    p: "問屋と締め日を入れます。",
    go: "vendor",
    word: "入れる",
  },
];
const boxes = (): Rows =>
  deliveries.map(
    (d, k) =>
      !ended(d) && {
        t: `${d.house}からの仕入れ`,
        sub: `${d.day}に届いた分`,
        p: (
          <>
            {dnow(d)}
            {waits(d).map(([l, t], n) => (
              <Fragment key={n}>
                <br />
                {l.i.name}は、{mark(t)}
              </Fragment>
            ))}
          </>
        ),
        go: "box",
        data: { "data-d": k },
        label: `${d.house}、${d.day}の仕入れを続ける`,
      },
  );
function sales(): Rows {
  const ask = bills.filter(sneed).length;
  return [
    (ask > 0 || stale(today)) && {
      t: "12月22日の売上",
      p: ask ? `確かめる会計が${ask}つあります。` : "刷った後に、売上が変わりました。",
      go: "sales",
      label: "売上を続ける",
    },
    ...past.map(
      (x): Row | false =>
        !x.printed && {
          t: `${dname(x)}の売上`,
          p: "日報を刷っていません。",
          go: "sales",
          data: { "data-day": days.indexOf(x) },
          label: `${dname(x)}の売上を続ける`,
        },
    ),
  ];
}
const manyTags = () => untagged().length > 3;
/** ほかの画面の、やりかけ */
function halfway(): Rows {
  const typed = !!(rval("rname") || rval("rjan")) && !S.redit && !S.rdone && !S.keepForm;
  return [
    typed && {
      t: "商品の登録",
      p: `${rtitle() || `JAN ${rval("rjan")}`}を、まだ登録していません。`,
      go: "regist",
      label: "商品の登録を続ける",
    },
    S.started &&
      ineeds().length + iready().length > 0 && {
        t: "商品一覧.csv の商品",
        p: inowText(),
        go: "file",
        label: "ファイルの商品を続ける",
      },
    all().length > 0 &&
      !(S.takeDone && S.tprinted) && {
        t: "2026年の棚卸し",
        p: S.takeDone ? "一覧の紙を刷っていません。" : takeNow(),
        go: "take",
        label: "棚卸しを続ける",
      },
    manyTags() && {
      t: "値札",
      p: (
        <>
          {untagged().length}商品の{mark("値札がまだ")}
        </>
      ),
      go: "goods",
      data: { "data-tags": "yet" },
      label: "値札を続ける",
    },
    kfull().length > 0 && {
      t: "まとめて登録",
      p: `表の${kfull().length}行を、まだ${S.kfrom ? "仕入れに足して" : "登録して"}いません。`,
      go: "bulk",
      label: "まとめて登録を続ける",
    },
    xrows.length > 0 && {
      t: "売価の一括変更",
      p: `リストの${xsum(xrows)}商品を、まだ変えていません。`,
      go: "reprice",
      label: "売価の一括変更を続ける",
    },
    rrest() > 0 && {
      t: "バックアップから戻した後",
      p: `入れ直すか決める記録が${rrest()}件あります。`,
      go: "backup",
      label: "入れ直す記録を続ける",
    },
  ];
}
/** 今回だけ安い原価で仕入れた分が売れた商品。押すと、その場で戻る */
const onces = (): Rows => [
  S.onceBack !== null && {
    t: `${S.onceBack.i.name}の原価`,
    p: `いつもの${S.onceBack.i.cost}円に戻しました。`,
    once: "undo",
    run: () => {
      if (S.onceBack) saveItem(S.onceBack.i, S.onceBack.was);
      S.onceBack = null;
    },
    word: "取り消す",
  },
  ...all()
    .filter(onceDue)
    .map((i) => ({
      t: `${i.name}の原価`,
      p: (
        <>
          {`安く仕入れた${onceN(i)}${i.unit}が売れました。`}
          <br />
          {`今 ${i.cost}円、いつも ${i.once?.cost}円`}
        </>
      ),
      once: i.name,
      run: () => {
        S.onceBack = { i, was: onceReset(i) };
      },
      word: `${i.once?.cost}円に戻す`,
    })),
];
const links = (): Rows =>
  (lrows().length > clashes().length && lrest()) || clashes().length > 3
    ? [
        {
          t: "レジの商品",
          p: (
            <>
              {lrest()}商品が、{mark("レジと違う")}
            </>
          ),
          go: "link",
          label: "レジの商品と合わせる",
        },
      ]
    : clashes().map((i) => ({
        t: `${i.name}の売価`,
        p: (
          <>
            {mark("レジと値段が違う")}
            {`　アプリ${i.price}円、レジ${i.clash}円`}
          </>
        ),
        go: "goods",
        data: { "data-name": i.name },
        label: `${i.name}の売価を続ける`,
      }));
const tags = (): Rows =>
  untagged().map(
    (i) =>
      !manyTags() && {
        t: `${i.name}の値札`,
        p: mark(`${i.price}円に替える`),
        go: "goods",
        data: { "data-name": i.name },
        label: `${i.name}の値札を続ける`,
      },
  );

/** 続ける先ごとの絵。バックアップには無い */
const ICONS: Partial<Record<Go, ReactNode>> = {
  box: ICON.box,
  vendor: ICON.box,
  goods: ICON.tag,
  regist: ICON.tag,
  bulk: ICON.tag,
  file: ICON.tag,
  reprice: ICON.tag,
  sales: ICON.receipt,
  link: ICON.receipt,
  config: ICON.receipt,
  take: ICON.list,
};
function Li({ t, sub, p, go, data, once, run, word = "続ける", label }: Row) {
  const icon = ICONS[go ?? "goods"];
  return (
    <li>
      {icon && <Svg>{icon}</Svg>}
      <div className="what">
        <b>{t}</b>
        {sub && <span>{sub}</span>}
        <p>{p}</p>
      </div>
      <button
        className="plain"
        data-go={go}
        data-once={once}
        {...data}
        aria-label={label}
        onClick={
          run &&
          (() => {
            run();
            summary();
            focusIn("todo", "[data-once]");
          })
        }
      >
        {word}
      </button>
    </li>
  );
}
function Todo() {
  const n = homeView.useKey();
  const parts = [firsts, boxes, sales, halfway, onces, links, tags];
  const rows = n ? parts.flatMap((f) => f()).filter((x) => x !== false) : [];
  return (
    <ul id="todo">
      <Fragment key={n}>
        {rows.map((x, k) => (
          <Li {...x} key={k} />
        ))}
        {n > 0 && !rows.length && (
          <li>
            <div className="what">
              <b>途中のものはありません</b>
            </div>
          </li>
        )}
      </Fragment>
    </ul>
  );
}

// ---- 今日の店
/** レジの売上を、いつの分まで受け取ったか */
function Reg() {
  if (reg.state === "new" || (reg.state === "check" && reg.from === "new"))
    return <span className="quiet">レジにまだつないでいません。</span>;
  if (reg.ok) return <span className="quiet">{reg.at}まで受け取りました。</span>;
  const again = reg.state === "expired" || reg.state === "check";
  const late = all().filter(unsent).length;
  return (
    <>
      <span className="ng">
        {again ? "レジとつなぎ直してください。" : "レジとつながりません。"}
      </span>
      <br />
      <span className="quiet">
        {reg.at}までの売上です。
        {!again && late > 0 && (
          <>
            <br />
            {late}商品の新しい売価が、レジに届いていません。
          </>
        )}
      </span>
      {again && (
        <>
          {" "}
          <button type="button" className="tlink2" data-go="config" data-c="reg">
            つなぎ直す
          </button>
        </>
      )}
    </>
  );
}
function Paper() {
  if (!bills.length) return "";
  if (!today.printed)
    return (
      <>
        日報はまだです。
        <button type="button" className="tlink2" data-go="sales">
          売上へ
        </button>
      </>
    );
  if (stale(today)) return "日報を刷った後に、売上が変わりました。";
  return <b>✓ 日報は{today.printed.at}に刷りました。</b>;
}
function Low() {
  const typed = (i: { limit?: unknown }) => Number(typeof i.limit === "number"); // 自分で数を決めた商品を先に出す
  const low = all()
    .filter(isLow)
    .sort(
      (a, b) =>
        typed(b) - typed(a) ||
        Number(have(a) > 0) - Number(have(b) > 0) ||
        daysLeft(a) - daysLeft(b) ||
        have(a) - have(b),
    );
  return (
    <>
      {low.slice(0, 5).map((i, k) => (
        <div key={k}>
          <dt>
            <button className="pick" data-go="goods" data-name={i.name}>
              {i.name}
            </button>
          </dt>
          <dd>
            {have(i)}
            {i.unit}
          </dd>
        </div>
      ))}
      {low.length > 5 && (
        <div>
          <dt>ほか{low.length - 5}商品</dt>
        </div>
      )}
      {!low.length && (
        <div>
          <dt>ありません</dt>
        </div>
      )}
    </>
  );
}
function Today() {
  const n = homeView.useKey();
  return (
    <>
      <p className="big" id="htotal">
        {n > 0 && (
          <Fragment key={n}>
            {stotal(today).toLocaleString("ja-JP")}
            <small>円</small>
          </Fragment>
        )}
      </p>
      <p id="hlink">{n > 0 && <Reg key={n} />}</p>
      <p className="quiet" id="hyest">
        {n > 0 && past.length > 0 && `昨日は${yen(stotal(past[0]))}でした。`}
      </p>
      <p id="hpaper">{n > 0 && <Paper key={n} />}</p>
      <h3 className="cut">もうすぐなくなる商品</h3>
      <dl id="low">{n > 0 && <Low key={n} />}</dl>
    </>
  );
}
/** 探す言葉を持って、商品の画面へ移る */
function findKey(e: KeyboardEvent<HTMLInputElement>) {
  if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
  e.preventDefault();
  const v = e.currentTarget.value;
  e.currentTarget.value = "";
  goTo(NAV("goods"), "in");
  setFind(v);
  refind();
  lookUp();
}
export const Home = () => (
  <main id="home" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="hq"
          autoComplete="off"
          placeholder="商品を探す（名前、色、番号、備考）"
          aria-label="商品を探す"
          onKeyDown={findKey}
        />
      </div>
      <div className="home">
        <h2>途中のもの</h2>
        <Todo />
      </div>
    </div>
    <section className="pane" aria-label="今日の店">
      <h2>12月22日（火）の売上</h2>
      <Today />
      <p className="bare">
        <button id="lowall" data-go="goods">
          少ない商品を全部見る
        </button>
      </p>
    </section>
  </main>
);
