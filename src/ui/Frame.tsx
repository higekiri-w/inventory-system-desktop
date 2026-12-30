// 画面の全部。1 つの画面のことは、この表にだけ足す。並びは下絵の body と同じ
import { arrive as boxesAt, Box, Boxes, boxesBack, Dlg, take as boxTake } from "./box";
import { Confirm, Small } from "./confirm";
import { arrive as homeAt, Home, summary } from "./screens/home";
import { arrive as goodsAt, Goods, gpaint, leave as goodsLeave } from "./screens/goods";
import { arrive as takeAt, Take, tfind, tpaint } from "./screens/take";
import { arrive as fileAt, File, ipaint } from "./screens/file";
import { arrive as salesAt, Sales, spaint } from "./screens/sales";
import { arrive as registAt, Regist, rpaint } from "./screens/regist";
import { arrive as vendorAt, Vendor, vpaint } from "./screens/vendor";
import { arrive as configAt, Config, cpaint } from "./screens/config";
import { arrive as repriceAt, Pickdlg, Reprice, xpaint } from "./screens/reprice";
import { arrive as histAt, Hist, leave as histLeave, load } from "./screens/hist";
import { arrive as bulkAt, Bulk, kdraw } from "./screens/bulk";
import { arrive as backupAt, Backup, upaint } from "./screens/backup";
import { pkind, Sheet, sheetDraw } from "./screens/sheet";
import { arrive as linkAt, Link, lpaint } from "./screens/link";
import { Boot } from "./screens/boot";
import { Catch, Shut } from "./parts";
import { Bar, Bye, Nav, type Go, type Route } from "./screens/shell";
import { S, on } from "./state";

const ADD = { go: "goods", add: "1" };
const ROUTES: Record<Go, Route> = {
  home: { title: "ホーム", View: Home, arrive: homeAt, back: summary },
  boxes: { title: "仕入れ", View: Boxes, arrive: boxesAt, back: boxesBack },
  box: {
    title: (d) => (d ? `${d.house} ${d.day}` : ""),
    View: Box,
    arrive: null,
    back: null,
    take: boxTake,
    nav: { go: "boxes" },
  },
  goods: {
    title: () => (S.adding ? "商品を登録" : "商品"),
    View: Goods,
    arrive: goodsAt,
    back: gpaint,
    leave: goodsLeave,
  },
  take: {
    title: "2026年の棚卸し",
    View: Take,
    arrive: takeAt,
    back: () => {
      tfind();
      tpaint();
    },
  },
  file: { title: "商品一覧.csv", View: File, arrive: fileAt, back: ipaint, nav: ADD },
  sales: { title: "売上", View: Sales, arrive: salesAt, back: spaint },
  regist: {
    title: () => (S.redit ? "登録の内容を直す" : "1つずつ登録"),
    View: Regist,
    arrive: registAt,
    back: rpaint,
    nav: ADD,
  },
  vendor: { title: "取引先", View: Vendor, arrive: vendorAt, back: vpaint },
  config: { title: "設定", View: Config, arrive: configAt, back: cpaint },
  reprice: { title: "売価の一括変更", View: Reprice, arrive: repriceAt, back: xpaint },
  hist: { title: "在庫の履歴", View: Hist, arrive: histAt, back: load, leave: histLeave },
  bulk: {
    title: () => (S.kfrom ? "商品を登録" : "まとめて登録"),
    View: Bulk,
    arrive: bulkAt,
    back: kdraw,
    nav: ADD,
  },
  backup: { title: "バックアップ", View: Backup, arrive: backupAt, back: upaint },
  sheet: {
    title: () => (pkind === "take" ? "棚卸しの一覧" : "仕入れと廃棄の紙"),
    View: Sheet,
    arrive: null,
    back: sheetDraw,
  },
  link: {
    title: "レジの商品と合わせる",
    View: Link,
    arrive: linkAt,
    back: lpaint,
    nav: { go: "config" },
  },
  boot: { title: "店の在庫", View: Boot, arrive: null, back: null },
};
/** つないでいない画面は、題と目次の印だけを残す */
const yet = (go: string, { title, nav }: Route): Route => ({
  title,
  nav,
  arrive: null,
  back: null,
  View: () => (
    <Shut id={go} title="まだ使えません">
      この画面は、作っている途中です。
    </Shut>
  ),
});
/** 描けなくなった画面は、もう欄が無いので、開いたときと戻ったときの動きも外す */
const broke = (go: string) => () => {
  Object.assign(routes[go as Go], { arrive: null, back: null, take: undefined, leave: undefined });
};
export const routes = Object.fromEntries(
  Object.entries(ROUTES).map(([go, r]) => [go, on(go as Go) ? r : yet(go, r)]),
) as Record<Go, Route>;

export function Frame() {
  return (
    <>
      <Bar />
      <Nav />
      <Pickdlg />
      <Confirm />
      <Small />
      <Dlg />
      <Bye />
      {Object.entries(routes).map(([go, { View }]) => (
        <Catch key={go} go={go} broke={broke(go)}>
          <View />
        </Catch>
      ))}
    </>
  );
}
