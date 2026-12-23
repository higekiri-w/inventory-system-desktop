// 下絵のままの関数を、型を付けて渡す口。組を JSX に替えるたびに中身が移り、最後に legacy ごと消える
import type { Delivery } from "../data/types";
import { kadd as kadd0 } from "./bulk";
import { enter as enter0, goTo as goTo0 } from "./shell";

export const kadd = (d: Delivery, no?: string, name?: string) => {
  (kadd0 as (d: Delivery, no?: string, name?: string) => void)(d, no, name);
};
export const enter = (at: { go: string; d?: Delivery }, way: "in" | "nav") => {
  (enter0 as (at: { go: string; d?: Delivery }, way: "in" | "nav") => void)(at, way);
};
export const goTo = (to: HTMLElement, way: "in" | "nav") => {
  (goTo0 as (to: HTMLElement, way: "in" | "nav") => void)(to, way);
};
export { summary } from "./home";
