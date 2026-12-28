// 取引先（#vendor）。メーカーは商品に、問屋は仕入れに結ぶ
import { Fragment, useState } from "react";
import { deliveries, saveDelivery } from "../data/box";
import { all, everything, saveItem } from "../data/goods";
import {
  CLOSE,
  DIRECT,
  addBrand,
  addHouse,
  askBrand,
  askBrandHouse,
  askBrandName,
  askCounts,
  askHouse,
  askHouseSave,
  askMerge,
  askUnmerge,
  brands,
  closeOf,
  houseOf,
  houses,
  nameKey,
  removeFrom,
  saveBrand,
  saveHouse,
} from "../data/regist";
import { send, type Job } from "../data/send";
import type { Brand, House } from "../data/types";
import { Btn, Err, H2, List, Missing, Pane, SearchBox, Svg, dataOf, noHit, view } from "../parts";
import { $, focusIn, plain } from "../shared";
import { S } from "../state";

S.vmerge = null;
S.vundo = null;
S.vnew = false;
let brand = true; // メーカーを見ている。false は問屋
type Partner = Brand | House;
let picked: Partner | undefined = brands.at(0);
let said = "";
/** 相手ごとの、打ちかけの名前。Enter で決めるか、元へ戻すまで持つ */
const half = new Map<Partner, string>();
/** 名前の欄のエラー */
let bad: string | undefined;
const vendorView = view();

const list = (): Partner[] => (brand ? brands : houses);
const kind = () => (brand ? "メーカー" : "問屋");
const hit = (x: { name: string }) => plain(x.name).includes(plain($("vq").value));
const used = (n: string) =>
  brand ? all().filter((i) => i.supplier === n).length : brands.filter((b) => b.house === n).length;
const uses = (n: string) => `${used(n)}${brand ? "商品" : "メーカー"}`;
/** 右の面の押しか返事で、右の面の中身が替わった時。左の押しで替わったら 0 */
let turned = 0;
const turn = (css: string) => {
  turned = Date.now();
  focusIn("vpane", css);
};
const close = () => {
  S.vnew = false;
  S.vmerge = S.vundo = null;
};
export function vpaint() {
  bad = undefined;
  turned = 0;
  picked ??= list().find(hit);
  vendorView.redraw();
}
/** 探す字が変わったとき。選んだ相手が一覧から外れたら、一覧の初めの相手を選ぶ */
const refind = () => {
  const same = picked && hit(picked);
  if (!same) {
    picked = list().find(hit);
    S.vmerge = S.vundo = null;
    said = "";
  }
  // 右の面が替わらなければ、作り直さない。打ちかけの名を残す
  if (same || S.vnew) vendorView.patch();
  else vpaint();
};
/** この画面へ移ってきたとき */
export const arrive: (t: HTMLElement) => void = () => {
  close();
  vpaint();
  $("vq").focus();
  // 仕入れを入れた後は、メーカーごとの件数が替わっている
  send<unknown>({
    read: true,
    what: "取引先",
    ask: askCounts,
    done: () => {
      if (S.vnew) focusIn("vpane", "input");
      else $("vq").focus();
    },
  });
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
        picked = list().at(0);
        vpaint();
      }}
    >
      {children}
    </button>
  );
}
/** 一覧の上の右端の、足すボタン */
function Add() {
  const n = vendorView.useKey();
  return (
    <button
      type="button"
      id="vadd"
      className="go add"
      onClick={() => {
        // 足している途中なら、打った字を残して、欄へ戻るだけにする
        if (!S.vnew) {
          close();
          S.vnew = true;
          vpaint();
        }
        focusIn("vpane", "input");
      }}
    >
      {n > 0 && `＋ 新しい${kind()}`}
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
          <th>{brand ? "問屋" : "締め日"}</th>
          <th className="num">{brand ? "商品" : "メーカー"}</th>
        </Fragment>
      )}
    </tr>
  );
}
function Rows() {
  const n = vendorView.useKey();
  const all = brand
    ? brands.map((b) => ({ of: b, name: b.name, tie: b.house || DIRECT }))
    : houses.map((h) => ({ of: h, name: h.name, tie: closeOf(h.cut) }));
  const v = n ? all.filter(hit) : [];
  return (
    <List
      id="vlist"
      onClick={(e) => {
        const name = dataOf(e, "tr")?.name;
        if (!name) return;
        picked = list().find((x) => x.name === name);
        close();
        said = "";
        vpaint();
        focusIn("vpane", "h2");
      }}
    >
      <Fragment key={n}>
        {v.map((x) => (
          <tr data-name={x.name} className={x.of === picked && !S.vnew ? "cur" : ""} key={x.name}>
            <td style={{ paddingLeft: 10 }}>
              <button className="pick">{x.name}</button>
            </td>
            <td>{x.tie}</td>
            <td className="num">{used(x.name)}</td>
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
const cls = (on = false) => `search${on ? " half" : ""}${bad ? " bad" : ""}`;
const New = () => (
  <>
    <H2>{`新しい${brand ? "メーカー" : "問屋"}`}</H2>
    <input className={cls()} data-vn="" autoComplete="off" aria-label="名前" />
    {bad && <Err>{bad}</Err>}
    <div className="ask">
      <Btn act="vsave" cls="main">
        足す
      </Btn>
      <Btn act="vstop" cls="undo drop">
        やめる
      </Btn>
    </div>
  </>
);
/** 統合すると移る仕入れの記録。0 なら言わない */
const got = (name: string) => {
  const n = brand && brands.find((b) => b.name === name)?.got;
  return n ? `と仕入れ${n}件` : "";
};
/** なくなるほうと、残るほう。keep が残るほう */
const Card = ({ keep, name, count }: { keep?: boolean; name: string; count: string }) => (
  <div className={keep ? "mg keep" : "mg lose"}>
    <small>{keep ? "残る" : "なくなる"}</small>
    <b>{name}</b>
    <span>{count}</span>
  </div>
);
const Stop = () => (
  <Btn act="vnojoin" cls="undo drop">
    やめる
  </Btn>
);
/** 開いている相手 name が残り、選んだ相手 gone がなくなる */
const Merge = ({ name, gone }: { name: string; gone: string }) => (
  <>
    <H2>{`${kind()}を統合する`}</H2>
    {gone ? (
      <div className="ask">
        <Card name={gone} count={uses(gone)} />
        <p className="mgto">
          <i aria-hidden="true">↓</i>
          {`${uses(gone)}${got(gone)}が移る`}
        </p>
        <Card
          keep
          name={name}
          count={`${uses(name)} → ${used(name) + used(gone)}${brand ? "商品" : "メーカー"}`}
        />
        <Btn act="vjoin" cls="main">
          統合する
        </Btn>
        <Stop />
      </div>
    ) : (
      <>
        <Card keep name={name} count={uses(name)} />
        <p style={{ marginTop: 14 }}>なくなるほうを選ぶ</p>
        {list()
          .filter((y) => y.name !== name)
          .map((y) => (
            <button type="button" className="pick2" data-act="vto" data-name={y.name} key={y.name}>
              {y.name}
              <small>{uses(y.name)}</small>
            </button>
          ))}
        <p className="bare">
          <Stop />
        </p>
      </>
    )}
  </>
);
const One = ({ x }: { x: Partner }) => {
  const { name } = x;
  const [first] = useState(half.get(x) ?? name); // 描き直しで変えると、React が value の属性まで書き替える
  // メーカーでは、結び先なしが ""
  const tie = brand ? houseOf(name) : closeOf(houses.find((h) => h.name === name)?.cut ?? null);
  // 選ぶ物に無い締め日も、今の値として並べる
  const ties = brand
    ? [...houses.map((h) => h.name), ""]
    : [...new Set([...Object.keys(CLOSE), tie])];
  return (
    <>
      <H2>{name}</H2>
      <div className="ask">
        <strong style={{ fontSize: 20 }}>{brand ? "問屋" : "締め日"}</strong>
        {ties.map((n) => (
          <button type="button" data-act="vset" data-name={n} aria-pressed={n === tie} key={n}>
            {n || DIRECT}
          </button>
        ))}
      </div>
      <div className="ask">
        <div className="named">
          <label style={{ fontSize: 16 }}>
            名前
            <input
              className={cls(half.has(x))}
              data-vr=""
              defaultValue={first}
              autoComplete="off"
              style={{ marginTop: 2 }}
            />
          </label>
          <button
            type="button"
            data-act="vreset"
            aria-label="元の名前に戻す"
            title="元の名前に戻す"
            hidden={!half.has(x)}
          >
            <Svg>
              <path d="M4 5v6h6M4.6 11a8 8 0 1 1-.4 5" />
            </Svg>
          </button>
        </div>
        {bad && <Err>{bad}</Err>}
        {list().length > 1 && (
          <Btn
            act="vmerge"
            cls="undo"
          >{`ほかの${brand ? "メーカー" : "問屋"}をここへ統合する`}</Btn>
        )}
      </div>
    </>
  );
};
function Body() {
  const x = picked;
  if (S.vmerge !== null && x) return <Merge name={x.name} gone={S.vmerge} />;
  if (S.vnew) return <New />;
  return (
    <>
      {x ? (
        <One x={x} />
      ) : (
        list().length > 0 && <Missing id="vq" title={`合う${kind()}はありません`} />
      )}
      {S.vundo && (
        <p className="bare">
          <Btn act="vback" cls="undo drop">
            統合を取り消す
          </Btn>
        </p>
      )}
    </>
  );
}

/** x に結んだ商品・メーカー・仕入れを、名 to へ移す。戻す関数を返す */
function move(x: Partner, to: string) {
  const from = x.name;
  const isBrand = !("cut" in x);
  const items = isBrand ? everything().filter((i) => i.supplier === from) : [];
  const bs = isBrand ? [] : brands.filter((b) => b.house === from);
  const ds = isBrand ? [] : deliveries.filter((d) => d.house === from);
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
/** 名前の欄の下に、断る訳を出す。打った字は残す。焦点を欄（input）へ移すのは、名を断られたときだけ。
 *  ほかの操作で欄へ移すと、続けて押した Enter が、打ちかけの名を決めてしまう */
function deny(why: string, css = "input") {
  S.vmerge = null;
  bad = why;
  vendorView.patch();
  turn(css);
}
const nameBox = () => $("vpane").getElementsByTagName("input")[0];
/** 打った名前。空か、もうあれば、断って undefined */
function typed(own?: Partner) {
  const n = nameKey(nameBox().value);
  const twin = list().find((y) => y !== own && nameKey(y.name) === n);
  if (!n) deny("名前を打つ");
  else if (twin)
    deny(own ? `もうあります。1つにするなら、${twin.name}を開いて統合する` : "もうあります");
  // 「問屋なし」と、見分けられなくなる
  else if (!brand && n === DIRECT) deny("この名前は使えません");
  else return n;
  return undefined;
}
/** 送って、返事を受ける。put は、画面の入れ物を直し、見せる相手と、下の帯の文を返す */
function write<T>(
  what: string,
  ask: Job<T>["ask"],
  put: (v: T) => [to: Partner, text: string, undo?: () => void],
  css = "h2",
) {
  send<T>({
    what,
    ask,
    done: (v) => {
      const [to, text, undo] = put(v);
      close();
      S.vundo = undo ?? null;
      picked = to;
      said = text;
      if (!hit(to)) $("vq").value = ""; // 書けた相手を、一覧にも出す
      vpaint();
      turn("h2");
    },
    refused: (why) => {
      deny(why, css);
    },
  });
}
/** 打つたび。元の名と違う間だけ、打ちかけとして持つ。前に断った訳は消す */
function keep(box: HTMLInputElement, x?: Partner) {
  bad = undefined;
  if (x && box.dataset.vr !== undefined) {
    if (box.value === x.name) half.delete(x);
    else half.set(x, box.value);
  }
  vendorView.patch();
}
function reset(x: Partner) {
  const box = nameBox();
  box.value = x.name;
  keep(box, x);
  box.focus();
}
function rename(x: Partner) {
  const n = nameBox().value.trim() === x.name ? x.name : typed(x);
  if (n === x.name) reset(x); // 直す物が無い
  if (!n || n === x.name) return;
  write<{ name: string }>(
    x.name,
    () => ("cut" in x ? askHouseSave(x, { name: n }) : askBrandName(x, n)),
    ({ name }) => {
      const from = x.name;
      half.delete(x);
      move(x, name);
      if ("cut" in x) saveHouse(x, { name });
      else saveBrand(x, { name });
      return [x, `${from}を${name}に直しました。`];
    },
    "input",
  );
}
/** x をなくし、開いている to に移す */
function join(x: Partner, to: Partner) {
  write(
    x.name,
    () => askMerge(x, to),
    () => {
      const was = { ...to };
      const back = move(x, to.name);
      const putBack = removeFrom(list(), x);
      // 残すほうの締め日が空なら引き継ぎ（D-209 の 3）、仕入れの数は足す
      if ("cut" in to && "cut" in x) saveHouse(to, { cut: to.cut ?? x.cut });
      if ("house" in to && "house" in x) saveBrand(to, { got: (to.got ?? 0) + (x.got ?? 0) });
      const undo = () => {
        back();
        putBack();
        Object.assign(to, was);
      };
      return [
        to,
        `${x.name}を${to.name}に統合しました。`,
        () => {
          write(x.name, askUnmerge, () => {
            undo();
            return [to, "統合を取り消しました。"];
          });
        },
      ];
    },
  );
}
function add() {
  const n = typed();
  if (!n) return;
  write<{ id: number; name: string }>(
    n,
    () => (brand ? askBrand(n) : askHouse(n)),
    ({ id, name }) => {
      // 裏側が、もう在る相手を返すことがある
      const has = list().find((y) => y.id === id);
      return [
        has ?? (brand ? addBrand(name, "", id) : addHouse(name, id)),
        `${name}を足しました。`,
      ];
    },
    "input",
  );
}
/** 結び先か締め日を決める。結び先なしは "" */
function set(x: Partner, n: string) {
  const cut = "cut" in x && !(n in CLOSE) ? x.cut : CLOSE[n]; // 選ぶ物に無い今の締め日を押したら、そのまま
  write<unknown>(
    x.name,
    () => ("cut" in x ? askHouseSave(x, { cut }) : askBrandHouse(x, n)),
    () => {
      if ("cut" in x) saveHouse(x, { cut });
      else saveBrand(x, { house: n });
      return [x, `${x.name}を「${n || DIRECT}」にしました。`];
    },
  );
}
function press(act: string, name = "") {
  const x = picked;
  const gone = list().find((y) => y.name === S.vmerge);
  // 裏側へ送る物。画面は、返事が来てから変える
  if (act === "vreset" && x) {
    reset(x);
    return;
  }
  if (act === "vback") S.vundo?.();
  if (act === "vsave") add();
  if (act === "vset" && x) set(x, name);
  if (act === "vrename" && x) rename(x);
  if (act === "vjoin" && x && gone) join(gone, x);
  if (["vback", "vsave", "vset", "vrename", "vjoin"].includes(act)) return;
  S.vundo = null;
  if (act === "vmerge") S.vmerge = "";
  if (act === "vto") S.vmerge = name;
  if (act === "vnojoin") S.vmerge = null;
  if (act === "vstop") S.vnew = false;
  vpaint();
  turn(S.vnew ? "input" : "h2");
}
function Detail() {
  const n = vendorView.useKey();
  return (
    <Pane
      id="vpane"
      aria-label="選んでいる取引先"
      onClick={(e) => {
        // 素早い 2 回目の押しが、替わった中身のボタンに当たらないように。detail が 0 なのは、キーボードと検査
        if (e.detail && Date.now() - turned < 500) return;
        const { act, name } = dataOf(e) ?? {};
        if (act) press(act, name);
      }}
      onInput={(e) => {
        keep(e.target as HTMLInputElement, picked);
      }}
      onKeyDown={(e) => {
        const t = e.target as HTMLElement;
        // 足すほうは「足す」のボタンでだけ決める。読んだ番号の Enter で、相手が増えないように
        if (e.key === "Enter" && !e.nativeEvent.isComposing && t.dataset.vr !== undefined)
          press("vrename");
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
        !(S.vmerge !== null && picked) &&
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
        <Add />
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
