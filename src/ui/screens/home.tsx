// ホーム（#home）の骨組み。下絵の静的な HTML の写し
import { SearchBox } from "../parts";

export const Home = () => (
  <main id="home" className="split" hidden>
    <div className="left">
      <div className="find">
        <SearchBox
          id="hq"
          autoComplete="off"
          placeholder="商品を探す（名前、色、番号、備考）"
          aria-label="商品を探す"
        />
      </div>
      <div className="home">
        <h2>途中のもの</h2>
        <ul id="todo" />
      </div>
    </div>
    <section className="pane" aria-label="今日の店">
      <h2>12月22日（火）の売上</h2>
      <p className="big" id="htotal" />
      <p id="hlink" />
      <p className="quiet" id="hyest" />
      <p id="hpaper" />
      <h3 className="cut">もうすぐなくなる商品</h3>
      <dl id="low" />
      <p className="bare">
        <button id="lowall" data-go="goods">
          少ない商品を全部見る
        </button>
      </p>
    </section>
  </main>
);
