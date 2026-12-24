// 取引先（#vendor）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Vendor = () => (
  <main id="vendor" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox id="vq" autoComplete="off" placeholder="名前で探す" aria-label="取引先を探す" />
        <div className="seg">
          <button id="vb">メーカー</button>
          <button id="vh">問屋</button>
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
            <tr id="vhead" />
          </thead>
          <tbody id="vlist" />
        </table>
      </div>
    </div>
    <section id="vpane" className="pane" aria-label="選んでいる取引先" />
    <footer>
      <p id="vwill" />
    </footer>
  </main>
);
