// 売価の一括変更（#reprice）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

/** 変える商品を選ぶ窓 */
export const Pickdlg = () => (
  <dialog id="pickdlg" aria-labelledby="pickt">
    <h2 id="pickt">変える商品を選ぶ</h2>
    <div className="pfind">
      <SearchBox
        id="pq"
        autoComplete="off"
        placeholder="名前、番号"
        aria-label="名前か番号で絞る"
      />
      <SearchBox
        id="pmaker"
        list="nmakers"
        autoComplete="off"
        placeholder="メーカー"
        aria-label="メーカーで絞る"
      />
      <select id="pdept" aria-label="部門で絞る" />
    </div>
    <div className="phead">
      <span id="pcount" role="status" />
      <button type="button" id="pall" className="tlink2" />
    </div>
    <div id="pgrid" />
    <div className="pfoot">
      <button type="button" id="pstop" className="tlink2">
        やめる
      </button>
      <button type="button" id="pgo" className="go" />
    </div>
  </dialog>
);
export const Reprice = () => (
  <main id="reprice" className="split" hidden>
    <div className="left">
      <header className="hrow">
        <p className="now" id="xnow" role="status" />
        <button type="button" id="xclear" className="tlink2">
          リストを空にする
        </button>
      </header>
      <div className="sheet">
        <table>
          <colgroup>
            <col className="x1" />
            <col className="x2" />
            <col className="x3" />
            <col className="x4" />
            <col className="x5" />
            <col className="x6" />
            <col />
            <col className="x7" />
          </colgroup>
          <thead>
            <tr>
              <th>商品</th>
              <th>大きさ</th>
              <th>色・柄</th>
              <th className="num">今の売価</th>
              <th className="num">新しい売価</th>
              <th className="num">原価</th>
              <th className="word quiet">状態</th>
              <th />
            </tr>
          </thead>
          <tbody id="xlist" />
        </table>
      </div>
    </div>
    <section id="xpane" className="pane" aria-label="リストに入れる商品">
      <div id="xdone" hidden />
      <div id="xpick">
        <h2 tabIndex={-1}>変える商品を足す</h2>
        <div className="xfind">
          <SearchBox
            id="xq"
            autoComplete="off"
            placeholder="読む、名前か番号を打つ"
            aria-label="変える商品を探す"
          />
        </div>
        <div id="xhits" />
        <div className="ask">
          <button type="button" id="xopenlist" className="sub2">
            一覧から選ぶ
          </button>
        </div>
      </div>
    </section>
    <footer>
      <p id="xwill" />
      <button id="xgo">売価を変える</button>
    </footer>
  </main>
);
