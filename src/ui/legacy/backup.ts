// 移した先と、ホームがまだ使う文字列の版。集めるときに消す
import { rrest } from "../screens/backup";
export { arrive, rrest, upaint } from "../screens/backup";
export const ropen = () =>
  rrest()
    ? `<li><div class="what"><b>バックアップから戻した後</b><p>入れ直すか決める記録が${rrest()}件あります。</p></div><button class="plain" data-go="backup" aria-label="入れ直す記録を続ける">続ける</button></li>`
    : "";
export function init() {}
