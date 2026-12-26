// 骨組みを描いてから、動かし始める。店の版（src/main.tsx）と検査（check/main.tsx）の両方が使う
import "./next.css";
import { flushSync } from "react-dom";
import type { Root } from "react-dom/client";
import { Frame, routes } from "./Frame";
import { init } from "./screens/shell";
export { close as shut } from "./screens/shell";

export function start(root: Root) {
  flushSync(() => {
    root.render(<Frame />);
  });
  init(routes);
}
