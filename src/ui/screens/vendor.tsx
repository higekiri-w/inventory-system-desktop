// 取引先（#vendor）。メーカーは商品に、問屋は仕入れに結ぶ
import { Fragment } from "react";
import { deliveries, saveDelivery } from "../data/box";
import { all, everything, saveItem } from "../data/goods";
import {
  addBrand,
  addHouse,
  brands,
  houses,
  removeFrom,
  saveBrand,
  saveHouse,
} from "../data/regist";
import { Btn, Err, H2, List, Missing, Pane, SearchBox, Slim, dataOf, noHit, view } from "../parts";
import { $, focusIn, plain } from "../shared";
import { S, on } from "../state";

S.vmerge = null;
S.vundo = null;
S.vnew = false;
let brand = true; // メーカーを見ている。false は問屋
let picked: string | undefined = brands.at(0)?.name;
let said = "";
/** 名前の欄のエラー */
let bad: string | undefined;
/** 取り消すボタンを出すか。右の面を作り直すときに決める */
let undoable = false;
const vendorView = view();

const list = (): { name: string }[] => (brand ? brands : houses);
const kind = () => (brand ? "メーカー" : "問屋");
const hit = (x: { name: string }) => plain(x.name).includes(plain($("vq").value));
const now = () => list().find((x) => x.name === picked);
const used = (n: string) =>
  brand ? all().filter((i) => i.supplier === n).length : brands.filter((b) => b.house === n).length;
const uses = (n: string) => `${used(n)}${brand ? "商品" : "メーカー"}`;
const close = () => {
  S.vnew = false;
  S.vmerge = S.vundo = null;
};
export function vpaint() {
  bad = undefined;
  undoable = !!S.vundo;
  picked ??= list().find(hit)?.name;
  vendorView.redraw();
}
/** 探す字が変わったとき。選んだ相手が一覧から外れたら、一覧の初めの相手を選ぶ */
const refind = () => {
  if (!list().some((x) => x.name === picked && hit(x))) {
    picked = undefined;
    S.vmerge = S.vundo = null;
    said = "";
  }
  vpaint();
};
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  close();
  vpaint();
  $("vq").focus();
};

function Kind({ id, on, children }: { id: string; on: boolean; children: string }) {
  const n = vendorView.useKey();
  return (
    <button
      id={id}
      aria-pressed={n ? brand === on : undefined}
      onClick={() => {
        brand = on;
        close();
        said = "";
        $("vq").value = "";
        picked = list().at(0)?.name;
        vpaint();
      }}
    >
      {children}
    </button>
  );
}
function Heads() {
  const n = vendorView.useKey();
  return (
    <tr id="vhead">
      {n > 0 && (
        <Fragment key={n}>
          <th>{brand ? "メーカー" : "問屋"}</th>
          <th>{!brand ? "締め日" : on("house") && "いつもの問屋"}</th>
          <th className="num">{brand ? "商品" : on("house") && "メーカー"}</th>
        </Fragment>
      )}
    </tr>
  );
}
function Rows() {
  const n = vendorView.useKey();
  const all = brand
    ? brands.map((b) => ({ name: b.name, tie: on("house") && (b.house || "直接") }))
    : houses.map((h) => ({ name: h.name, tie: h.close }));
  const v = n ? all.filter(hit) : [];
  return (
    <List
      id="vlist"
      onClick={(e) => {
        const name = dataOf(e, "tr")?.name;
        if (!name) return;
        picked = name;
        close();
        said = "";
        vpaint();
        focusIn("vpane", "h2");
      }}
    >
      <Fragment key={n}>
        {v.map((x) => (
          <tr data-name={x.name} className={x.name === picked && !S.vnew ? "cur" : ""} key={x.name}>
            <td style={{ paddingLeft: 10 }}>
              <button className="pick">{x.name}</button>
            </td>
            <td>{x.tie}</td>
            <td className="num">{(brand || on("house")) && used(x.name)}</td>
          </tr>
        ))}
        {n > 0 && !v.length && (
          <tr>
            <td colSpan={3} style={{ overflowWrap: "anywhere" }}>
              {all.length ? noHit("vq", kind()) : "まだありません。"}
            </td>
          </tr>
        )}
      </Fragment>
    </List>
  );
}
const cls = () => (bad ? "search bad" : "search");
const New = () => (
  <>
    <H2>{`新しい${brand ? "メーカー" : "問屋"}`}</H2>
    <input className={cls()} data-vn="" autoComplete="off" aria-label="名前" />
    {bad && <Err>{bad}</Err>}
    <div className="ask">
      <Btn act="vsave" cls="main">
        足す
      </Btn>
      <Btn act="vstop" cls="undo">
        やめる
      </Btn>
    </div>
  </>
);
const Merge = ({ name, to }: { name: string; to: string }) => (
  <>
    <H2>{`${name}をまとめる`}</H2>
    {to ? (
      <div className="ask">
        <strong style={{ fontSize: 22 }}>{`${to}にまとめますか`}</strong>
        <p>{`${uses(name)}が${to}に移り、${name}はなくなります。`}</p>
        <Btn act="vjoin" cls="main">
          まとめる
        </Btn>
        <Btn act="vnojoin" cls="undo">
          やめる
        </Btn>
      </div>
    ) : (
      <>
        <p style={{ marginTop: 8 }}>どれと同じですか</p>
        {list()
          .filter((y) => y.name !== name)
          .map((y) => (
            <button type="button" className="pick2" data-act="vto" data-name={y.name} key={y.name}>
              {y.name}
              <small>{uses(y.name)}</small>
            </button>
          ))}
        <p className="bare">
          <Btn act="vnojoin" cls="undo">
            やめる
          </Btn>
        </p>
      </>
    )}
  </>
);
const One = ({ name }: { name: string }) => {
  const house = brands.find((b) => b.name === name)?.house ?? "";
  const tie = brand ? house || "直接" : houses.find((h) => h.name === name)?.close;
  const ties = brand
    ? [...houses.map((h) => h.name), "直接"]
    : ["20日", "月末", "12月分は翌年", "締め日なし"];
  if (!on("vendorEdit"))
    return (
      <>
        <H2>{name}</H2>
        <Slim rows={[brand ? ["商品", uses(name)] : ["締め日", tie]]} />
      </>
    );
  return (
    <>
      <H2>{name}</H2>
      <div className="ask">
        <strong style={{ fontSize: 20 }}>{brand ? "いつもの問屋" : "締め日"}</strong>
        {ties.map((n) => (
          <button type="button" data-act="vset" data-name={n} aria-pressed={n === tie} key={n}>
            {n}
          </button>
        ))}
      </div>
      <div className="ask">
        <label style={{ fontSize: 16 }}>
          名前
          <input
            className={cls()}
            data-vr=""
            defaultValue={name}
            autoComplete="off"
            style={{ marginTop: 2 }}
          />
        </label>
        {bad && <Err>{bad}</Err>}
        <Btn act="vrename" cls="sub2">
          この名前に直す
        </Btn>
        {list().length > 1 && (
          <Btn act="vmerge" cls="undo">{`ほかの${brand ? "メーカー" : "問屋"}とまとめる`}</Btn>
        )}
      </div>
    </>
  );
};
function Body() {
  const x = now();
  if (S.vmerge !== null && x) return <Merge name={x.name} to={S.vmerge} />;
  if (S.vnew) return <New />;
  return (
    <>
      {x ? (
        <One name={x.name} />
      ) : (
        list().length > 0 && <Missing id="vq" title={`合う${kind()}はありません`} />
      )}
      {undoable && (
        <p className="bare">
          <Btn act="vback" cls="undo">
            まとめたのを取り消す
          </Btn>
        </p>
      )}
      {on("vendorEdit") && (
        <div className="ask">
          <Btn act="vadd" cls="sub2">{`＋ ${brand ? "メーカー" : "問屋"}を足す`}</Btn>
        </div>
      )}
    </>
  );
}

/** 商品と仕入れの結び先を、from から to へ移す。戻す関数を返す */
function move(from: string, to: string) {
  const items = brand ? everything().filter((i) => i.supplier === from) : [];
  const bs = brand ? [] : brands.filter((b) => b.house === from);
  const ds = brand ? [] : deliveries.filter((d) => d.house === from);
  const tie = (n: string) => {
    for (const i of items) saveItem(i, { supplier: n });
    for (const b of bs) saveBrand(b, { house: n });
    for (const d of ds) saveDelivery(d, { house: n });
  };
  tie(to);
  return () => {
    tie(from);
  };
}
/** 打った名前。空か、もうあれば、欄の下に出して undefined */
function typed(css: string, taken: string) {
  const box = $("vpane").querySelector<HTMLInputElement>(css);
  const n = box?.value.normalize("NFKC").trim() ?? "";
  if (n && !list().some((y) => y.name === n)) return n;
  bad = n ? taken : "名前を打つ";
  vendorView.patch();
  box?.focus();
  return undefined;
}
function rename(from: string): boolean {
  const box = $("vpane").querySelector<HTMLInputElement>("[data-vr]");
  if (box?.value.normalize("NFKC").trim() === from) return false;
  const n = typed("[data-vr]", "もうあります。まとめるなら下から");
  if (!n) return false;
  move(from, n);
  said = `${from}を${n}に直しました。`;
  const b = brands.find((y) => y.name === from);
  const h = houses.find((y) => y.name === from);
  if (brand && b) saveBrand(b, { name: n });
  if (!brand && h) saveHouse(h, { name: n });
  picked = n;
  return true;
}
function join(from: string, to: string) {
  const back = move(from, to);
  const x = now();
  const putBack = x && removeFrom(list(), x);
  picked = to;
  S.vmerge = null;
  said = `${from}を${to}にまとめました。`;
  S.vundo = () => {
    back();
    putBack?.();
    picked = from;
  };
}
function add(): boolean {
  const n = typed("[data-vn]", "もうあります");
  if (!n) return false;
  if (brand) addBrand(n);
  else addHouse(n);
  picked = n;
  S.vnew = false;
  said = `${n}を足しました。`;
  return true;
}
/** 結び先か締め日を決める */
function set(name: string, n: string) {
  const b = brands.find((y) => y.name === name);
  const h = houses.find((y) => y.name === name);
  if (brand && b) saveBrand(b, { house: n === "直接" ? "" : n });
  if (!brand && h) saveHouse(h, { close: n });
  said = `${name}を「${n}」にしました。`;
}
function press(act: string, name = "") {
  if (act === "vback" && !S.vundo) return;
  const x = now()?.name ?? "";
  if (act !== "vback") S.vundo = null;
  if (act === "vset") set(x, name);
  if (act === "vrename" && !rename(x)) return;
  if (act === "vmerge") S.vmerge = "";
  if (act === "vto") S.vmerge = name;
  if (act === "vnojoin") S.vmerge = null;
  if (act === "vjoin" && S.vmerge) join(x, S.vmerge);
  if (act === "vback") {
    S.vundo?.();
    S.vundo = null;
    said = "取り消しました。";
  }
  if (act === "vadd") S.vnew = true;
  if (act === "vstop") S.vnew = false;
  if (act === "vsave" && !add()) return;
  vpaint();
  focusIn("vpane", S.vnew ? "[data-vn]" : "h2");
}
function Detail() {
  const n = vendorView.useKey();
  return (
    <Pane
      id="vpane"
      aria-label="選んでいる取引先"
      onClick={(e) => {
        const { act, name } = dataOf(e) ?? {};
        if (act) press(act, name);
      }}
    >
      {n > 0 && <Body key={n} />}
    </Pane>
  );
}
function Will() {
  const n = vendorView.useKey();
  return (
    <p id="vwill">
      {n > 0 &&
        !(S.vmerge !== null && now()) &&
        (said || `${brand ? "メーカー" : "問屋"} ${list().length}`)}
    </p>
  );
}
export const Vendor = () => (
  <main id="vendor" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="vq"
          autoComplete="off"
          placeholder="名前で探す"
          aria-label="取引先を探す"
          onInput={refind}
        />
        <div className="seg">
          <Kind id="vb" on={true}>
            メーカー
          </Kind>
          <Kind id="vh" on={false}>
            問屋
          </Kind>
        </div>
      </div>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="v1" />
            <col className="v2" />
            <col />
          </colgroup>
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
    </footer>
  </main>
);
