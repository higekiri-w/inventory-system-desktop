// 移した先と、商品がまだ使う文字列の版。集めるときに消す
export { arrive, deptOptions, openEdit, prefill, rclear, rpaint } from "../screens/regist";

const svg = (p: string) => `<svg viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`;
export const ICO = {
  price: svg('<path d="M3 12V4h8l10 10-8 8z"/><circle cx="7.5" cy="8.5" r="1.3"/>'),
  count: svg('<path d="M4 20h4L19 9l-4-4L4 16zM13 7l4 4"/>'),
  loss: svg('<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>'),
  go: svg('<path d="M9 5l7 7-7 7"/>'),
};
export const more1 = (act: string, t: string) =>
  `<button type="button" data-act="${act}">${t}${ICO.go}</button>`;

export function init() {}
