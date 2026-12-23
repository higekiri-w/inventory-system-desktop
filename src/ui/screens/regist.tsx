// 1 つずつ登録（#regist）の骨組み。下絵の静的な HTML の写し

export const Regist = () => (
  <main id="regist" className="split" hidden>
    <div className="left">
      <div className="form" id="form">
        <h2>バーコード</h2>
        <div className="row">
          <label className="w2">
            JAN
            <input
              id="rjan"
              className="jan"
              inputMode="numeric"
              autoComplete="off"
              placeholder="読むか、番号を打つ"
            />
          </label>
          <button type="button" id="rnojan" aria-pressed="false">
            JANがない
          </button>
        </div>
        <h2>どの商品か</h2>
        <div className="row">
          <label>
            商品名
            <input id="rname" autoComplete="off" />
          </label>
          <label>
            太さ・大きさ（あれば）
            <input id="rsize" autoComplete="off" />
          </label>
          <label>
            色・柄・番号（あれば）
            <input id="rcolor" autoComplete="off" />
          </label>
        </div>
        <div className="row">
          <div className="cell">
            <span className="cap">メーカー</span>
            <button type="button" id="rmk" className="pickbox" aria-label="メーカーを選ぶ">
              選ぶ
            </button>
          </div>
          <label>
            部門
            <select id="rdept" />
          </label>
          <label>
            品番（あれば）
            <input id="rcode" autoComplete="off" />
          </label>
        </div>
        <h2>値段と数</h2>
        <div className="row">
          <label>
            原価（税抜）
            <input id="rcost" className="n" inputMode="numeric" autoComplete="off" />
          </label>
          <label>
            売価（税込）
            <input id="rprice" className="n" inputMode="numeric" autoComplete="off" />
          </label>
          <label>
            数え方
            <select id="runit" />
          </label>
        </div>
        <div className="row">
          <div className="cell" id="rqtycell">
            <label htmlFor="rqty">今、店にある数</label>
            <span className="step">
              <button type="button" data-step="-1" aria-label="1減らす">
                −
              </button>
              <input
                id="rqty"
                className="n"
                inputMode="numeric"
                autoComplete="off"
                defaultValue="0"
              />
              <button type="button" data-step="1" aria-label="1増やす">
                ＋
              </button>
            </span>
          </div>
          <label className="opt2">
            知らせる数（あれば）
            <input id="rlow" inputMode="numeric" autoComplete="off" />
          </label>
          <label>
            備考（あれば）
            <input id="rnote" autoComplete="off" />
          </label>
        </div>
        <div className="row">
          <div className="cell w2">
            <span className="cap">ばらすと増える商品（あれば）</span>
            <button type="button" id="rparts" className="pickbox" />
          </div>
        </div>
      </div>
    </div>
    <section id="rpane" className="pane" aria-label="登録する商品" />
    <footer>
      <p id="rwill" />
      <button id="rgo">登録する</button>
    </footer>
  </main>
);
