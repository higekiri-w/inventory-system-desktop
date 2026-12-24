// 移した先と、ホームがまだ使う文字列の版。集めるときに消す
import { xrows, xsum } from "../screens/reprice";
export { arrive, xpaint, xrows, xsum } from "../screens/reprice";
export const xopen = () =>
  xrows.length
    ? `<li><div class="what"><b>売価の一括変更</b><p>リストの${xsum(xrows)}商品を、まだ変えていません。</p></div><button class="plain" data-go="reprice" aria-label="売価の一括変更を続ける">続ける</button></li>`
    : "";
export function init() {}
