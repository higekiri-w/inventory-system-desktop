// 下絵の body の並び。画面の骨組みは screens/ が持つ。中身を下絵の関数が書き込む所は、組を JSX に替えるまで空のまま
import { Boxes, Box, Dlg } from "./box";
import { Backup } from "./screens/backup";
import { Boot } from "./screens/boot";
import { Bulk } from "./screens/bulk";
import { Config } from "./screens/config";
import { File } from "./screens/file";
import { Goods } from "./screens/goods";
import { Hist } from "./screens/hist";
import { Home } from "./screens/home";
import { Link } from "./screens/link";
import { Pickdlg, Reprice } from "./screens/reprice";
import { Regist } from "./screens/regist";
import { Sales } from "./screens/sales";
import { Sheet } from "./screens/sheet";
import { Take } from "./screens/take";
import { Vendor } from "./screens/vendor";

export function Frame() {
  return (
    <>
      <nav aria-label="店の在庫">
        <button data-go="home">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3 11 12 4l9 7v9h-6v-6H9v6H3z" />
          </svg>
          ホーム
        </button>
        <button data-go="boxes">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3 8l9-4 9 4v9l-9 4-9-4z" />
            <path d="M3 8l9 4 9-4M12 12v9" />
          </svg>
          仕入れ
        </button>
        <button data-go="goods">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3 12V4h8l10 10-8 8z" />
            <circle cx="7.5" cy="8.5" r="1.3" />
          </svg>
          商品
        </button>
        <button data-go="goods" data-add="1" className="sub">
          商品を登録
        </button>
        <button data-go="reprice" className="sub">
          売価の一括変更
        </button>
        <button data-go="sales">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M6 3h12v18l-3-2-3 2-3-2-3 2z" />
            <path d="M9 8h6M9 12h6" />
          </svg>
          売上
        </button>
        <button data-go="take">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M5 5h14v16H5zM9 3h6v4H9z" />
            <path d="M9 13l2 2 4-4" />
          </svg>
          棚卸し
        </button>
        <button data-go="hist">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l4 2" />
          </svg>
          在庫の履歴
        </button>
        <button data-go="vendor" className="low push">
          取引先
        </button>
        <button data-go="backup" className="low">
          バックアップ
        </button>
        <button data-go="config" className="low">
          設定
        </button>
        <button data-go="config" data-c="size" className="low">
          文字の大きさ
        </button>
      </nav>
      <div id="bar">
        <ol id="trail" aria-label="ここまでの道筋" />
        <button type="button" id="bnewbox" className="go">
          ＋ 新しい仕入れ
        </button>
        <button type="button" id="bnew" className="go">
          ＋ 商品を登録
        </button>
        <button type="button" id="more" className="go">
          ＋ 商品を登録
        </button>
        <div id="lost" role="alert" hidden>
          <span className="ng">保存できませんでした。</span>
          <span id="lostkeep">打った内容は残っています。</span>
          <button type="button" id="lostgo" className="tlink2">
            保存しないで移る
          </button>
          <button type="button" id="lostdo" className="go">
            もう一度保存
          </button>
        </div>
      </div>
      <Pickdlg />
      <Dlg />
      <Home />
      <Boxes />
      <Box />
      <Goods />
      <Take />
      <File />
      <Sales />
      <Regist />
      <Vendor />
      <Config />
      <Reprice />
      <Hist />
      <Bulk />
      <Backup />
      <Sheet />
      <Link />
      <Boot />
    </>
  );
}
