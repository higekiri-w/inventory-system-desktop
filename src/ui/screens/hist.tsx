// 在庫の履歴（#hist）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Hist = () => (
  <main id="hist" className="split" hidden>
    <div className="left">
      <div className="find two2">
        <SearchBox
          id="wq"
          autoComplete="off"
          placeholder="商品を探す（名前、色、番号）"
          aria-label="商品を探す"
        />
        <select id="wkind" aria-label="何があったか" />
        <select id="wspan" aria-label="期間">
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
          <tbody id="wlist" />
        </table>
      </div>
    </div>
    <section id="wpane" className="pane" aria-label="選んでいる記録" />
    <footer>
      <p id="wwill" />
      <button id="wpaper">仕入れと廃棄の紙を見る</button>
    </footer>
  </main>
);
