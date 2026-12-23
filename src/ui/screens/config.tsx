// 設定（#config）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Config = () => (
  <main id="config" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox id="cq" autoComplete="off" placeholder="設定を探す" aria-label="設定を探す" />
      </div>
      <div className="sheet" id="clist" />
    </div>
    <section id="cpane" className="pane" aria-label="選んでいる設定" />
    <footer>
      <p id="cwill" />
    </footer>
  </main>
);
