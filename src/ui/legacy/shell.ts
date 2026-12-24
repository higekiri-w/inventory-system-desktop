// @ts-nocheck 移した先と、ホームがまだ使う文字列の版。集めるときに消す
import { unsent } from "../box";
import { reg } from "../data/config";
import { all } from "../data/goods";
import { goTo, init as start } from "../screens/shell";
import { NAV } from "../shared";
import { $ } from "./base";
import { refind, setFind } from "./goods";
export * from "../screens/shell";

const reglink = (t) =>
  `<button type="button" class="tlink2" data-go="config" data-c="reg">${t}</button>`;
export const regText = () =>
  reg.state === "new" || (reg.state === "check" && reg.from === "new")
    ? `<span class="quiet">レジにまだつないでいません。</span>`
    : reg.state === "expired" || reg.state === "check"
      ? `<span class="ng">レジとつなぎ直してください。</span><br><span class="quiet">${reg.at}までの売上です。</span> ${reglink("つなぎ直す")}`
      : reg.ok
        ? `<span class="quiet">${reg.at}まで受け取りました。</span>`
        : `<span class="ng">レジとつながりません。</span><br><span class="quiet">${reg.at}までの売上です。${all().some(unsent) ? `<br>${all().filter(unsent).length}商品の新しい売価が、レジに届いていません。` : ""}</span>`;

export function init() {
  start();
  $("hq").addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.isComposing) return;
    e.preventDefault();
    const v = $("hq").value;
    $("hq").value = "";
    goTo(NAV("goods"), "in");
    setFind(v);
    refind();
  });
}
