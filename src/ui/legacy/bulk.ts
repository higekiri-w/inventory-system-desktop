// 移した先と、ホームがまだ使う文字列の版。集めるときに消す
import { kfull } from "../screens/bulk";
import { S } from "../state";
export { arrive, forget, kadd, kdraw, kfull } from "../screens/bulk";
export const kopen = () =>
  kfull().length
    ? `<li><div class="what"><b>まとめて登録</b><p>表の${kfull().length}行を、まだ${S.kfrom ? "仕入れに足して" : "登録して"}いません。</p></div><button class="plain" data-go="bulk" aria-label="まとめて登録を続ける">続ける</button></li>`
    : "";
export function init() {}
