// 移した先。集めるときに消す
import { LINKGO } from "./base";
export { arrive, lpaint, lrest, lrows, makeLinks } from "../screens/link";
export function init() {
  LINKGO.dataset.go = "link";
}
