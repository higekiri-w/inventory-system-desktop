import { everything, items, more } from "../../data/goods";

// 途中まで数えた見本
const prev = [2, 3, 4, 2, 0, null, 5, 3, 2, 6, 2, 9, 10, 6, 20, 2, 8];
everything().forEach((i, k) => {
  i.prev = prev[k];
});
if (items.length) {
  Object.assign(more[0], { count: 4, app: 4, day: "12月21日" });
  Object.assign(more[2], {
    count: 6,
    app: 6,
    day: "12月21日",
    again: "数えた日に、1本売れています。",
  });
  Object.assign(more[5], { count: 12, app: 12, day: "12月21日" });
}
