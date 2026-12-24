// 紙（#sheet）。棚卸しの一覧と、月ごとの仕入れ・廃棄を、日報と同じ見せ方で刷る
import { Fragment, type MouseEvent, type ReactNode } from "react";
import { deliveries } from "../data/box";
import { all } from "../data/goods";
import { summary } from "../legacy/home";
import { REPAINT, enter } from "../legacy/shell";
import { view } from "../parts";
import { $, NAV, clock, dkey, focusIn, yen } from "../shared";
import { S } from "../state";
import { amt, tdata, total } from "./take";

export let pkind = "take"; // take 棚卸しの一覧 / hist 仕入れと廃棄
let month = 12;
let at = ""; // 開いた時刻
let sent = ""; // 印刷へ送った時刻
const sheetView = view();

const monthOf = (day: string) => Math.floor(dkey(day) / 100);
interface Moved {
  day: string;
  from?: string;
  name: string;
  unit: string;
  n: number;
  cost: number;
}
function monthMoves() {
  const inn: Moved[] = deliveries.flatMap((d) =>
    d.lines
      .filter((l) => l.put)
      .map((l) => ({
        day: d.day,
        from: d.house,
        name: l.i.name,
        unit: l.i.unit,
        n: l.put,
        cost: l.i.cost,
      })),
  );
  const out: Moved[] = all().flatMap((i) =>
    i.moves
      .filter((m) => m.w.endsWith(" 廃棄・破損"))
      .map((m) => ({
        day: m.w.split(" ")[0].replace("今日", "12月22日"),
        name: i.name,
        unit: i.unit,
        n: -m.n,
        cost: i.cost,
      })),
  );
  return [inn, out].map((v) =>
    v.filter((x) => monthOf(x.day) === month).sort((a, b) => dkey(a.day) - dkey(b.day)),
  );
}

// ---- 描く
export function sheetDraw(): void {
  sheetView.redraw();
}
export function openSheet(kind: "take" | "hist") {
  pkind = kind;
  month = 12;
  at = clock();
  sent = "";
  enter({ go: "sheet" }, "in", NAV(kind));
  sheetDraw();
  $("pdesk").scrollTop = 0;
  $("pdesk").focus();
}
function turn(n: number) {
  month += n;
  sent = "";
  sheetDraw();
  $("pdesk").scrollTop = 0;
}

/** 見出し。true は、数の列 */
type Heads = [string, boolean?][];
const Cells = ({ heads, v }: { heads: Heads; v: ReactNode[] }) => (
  <tr>
    {v.map((x, k) => (
      <td className={heads[k][1] ? "num" : heads[k][0] === "番号" ? "jan" : ""} key={k}>
        {x}
      </td>
    ))}
  </tr>
);
const Paper = ({ heads, sum, children }: { heads: Heads; sum?: number; children: ReactNode }) => (
  <table>
    <thead>
      <tr>
        {heads.map(([t, num]) => (
          <th className={num ? "num" : ""} key={t}>
            {t}
          </th>
        ))}
      </tr>
    </thead>
    <tbody>{children}</tbody>
    {sum !== undefined && (
      <tfoot>
        <tr>
          <td colSpan={heads.length - 1}>合計</td>
          <td className="num">{yen(sum)}</td>
        </tr>
      </tfoot>
    )}
  </table>
);
const Top = ({ title, sum, note }: { title: string; sum: number; note: string }) => (
  <>
    <div className="top">
      <h1>{title}</h1>
      <p>{`12月22日 ${at}現在`}</p>
    </div>
    <p className="sum">
      {yen(sum)}
      <small>{note}</small>
    </p>
  </>
);
const STOCK: Heads = [
  ["商品"],
  ["番号"],
  ["数量", true],
  ["売価", true],
  ["原価", true],
  ["金額", true],
];
const LATE: Heads = [["仕入れ先"], ["届いた日"], ["商品"], ["数量", true]];
function Stock() {
  const t = S.tfix ?? tdata();
  const makers = [...new Set(t.rows.map((x) => x.maker))].sort((a, b) => a.localeCompare(b, "ja"));
  return (
    <>
      <Top
        title="棚卸しの一覧　2026年"
        sum={t.sum}
        note={`原価の合計（税抜）　${t.rows.length}商品`}
      />
      <h2>在庫のある商品</h2>
      <Paper heads={STOCK} sum={t.sum}>
        {makers.map((k) => (
          <Fragment key={k}>
            <tr className="grp">
              <td colSpan={6}>{k || "メーカーなし"}</td>
            </tr>
            {t.rows
              .filter((x) => x.maker === k)
              .sort((a, b) => a.name.localeCompare(b.name, "ja", { numeric: true }))
              .map((x) => (
                <Cells
                  heads={STOCK}
                  v={[
                    x.name,
                    x.no,
                    `${x.n}${x.unit}`,
                    yen(x.price ?? 0),
                    yen(x.cost),
                    yen(amt(x.n, x.cost)),
                  ]}
                  key={x.name}
                />
              ))}
          </Fragment>
        ))}
      </Paper>
      {t.late.length > 0 && (
        <>
          <h2>翌年に払うので、合計に入れていない仕入れ</h2>
          <Paper heads={LATE}>
            {t.late.map((x, k) => (
              <Cells heads={LATE} v={[x.house, x.day, x.name, `${x.n}${x.unit}`]} key={k} />
            ))}
          </Paper>
        </>
      )}
    </>
  );
}
const NUMS: Heads = [
  ["数量", true],
  ["原価", true],
  ["金額", true],
];
const IN: Heads = [["日"], ["仕入れ先"], ["商品"], ...NUMS];
const OUT: Heads = [["日"], ["商品"], ...NUMS];
/** その月の仕入れか廃棄 */
const Moves = ({ heads, v }: { heads: Heads; v: Moved[] }) =>
  v.length ? (
    <Paper heads={heads} sum={total(v)}>
      {v.map((x, k) => (
        <Cells
          heads={heads}
          v={[
            x.day,
            ...(x.from === undefined ? [] : [x.from]),
            x.name,
            `${x.n}${x.unit}`,
            yen(x.cost),
            yen(amt(x.n, x.cost)),
          ]}
          key={k}
        />
      ))}
    </Paper>
  ) : (
    <p>この月はありません。</p>
  );
function Month() {
  const [inn, out] = monthMoves();
  return (
    <>
      <Top
        title={`仕入れと廃棄　2026年${month}月`}
        sum={total(inn)}
        note="仕入れた原価の合計（税抜）"
      />
      <h2>仕入れ</h2>
      <Moves heads={IN} v={inn} />
      <h2>廃棄・破損</h2>
      <Moves heads={OUT} v={out} />
    </>
  );
}
function Head() {
  const on = sheetView.useKey() > 0;
  return (
    <header id="phead" hidden={on && pkind === "take"}>
      <div className="days">
        <button
          id="pprev"
          disabled={on && month <= Math.min(...deliveries.map((d) => monthOf(d.day)), 12)}
          onClick={() => {
            turn(-1);
          }}
        >
          ‹ 前の月
        </button>
        <h2 id="ptitle">{on && `2026年${month}月`}</h2>
        <button
          id="pnext"
          disabled={on && month >= 12}
          onClick={() => {
            turn(1);
          }}
        >
          次の月 ›
        </button>
      </div>
    </header>
  );
}
function Desk() {
  const n = sheetView.useKey();
  return (
    <article id="ppaper" aria-label="印刷する紙">
      {n > 0 && (pkind === "take" ? <Stock key={n} /> : <Month key={n} />)}
    </article>
  );
}
function Will() {
  if (sent) return `${sent}に印刷へ送りました。`;
  if (pkind === "take") {
    const t = S.tfix ?? tdata();
    return (
      <>
        <b>{yen(t.sum)}</b>
        {t.rows.length}商品
      </>
    );
  }
  return (
    <>
      <b>{yen(total(monthMoves()[0]))}</b>
      {month}月の仕入れ
    </>
  );
}
function back() {
  enter({ go: pkind }, "in");
  REPAINT[pkind]();
  focusIn(pkind === "take" ? "tpane" : "wpane", "h2");
}
function print(e: MouseEvent) {
  if (e.detail > 1) return;
  try {
    window.print();
  } catch {
    /* 見本の置き場所によっては印刷の画面を開けない */
  }
  sent = clock();
  if (pkind === "take") S.tprinted = true;
  sheetDraw();
  summary();
}
function Foot() {
  const on = sheetView.useKey() > 0;
  return (
    <footer>
      <p id="pwill">{on && <Will />}</p>
      <button id="pback" className="back" onClick={back}>
        戻る
      </button>
      <button id="pprint" onClick={print}>
        {on && (sent ? "もう一度刷る" : "刷る")}
      </button>
    </footer>
  );
}
export const Sheet = () => (
  <main id="sheet" className="split one" hidden>
    <div className="left">
      <Head />
      <div className="desk" id="pdesk" tabIndex={-1}>
        <Desk />
      </div>
    </div>
    <Foot />
  </main>
);
