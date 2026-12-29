// マウスの押しを、browser と同じ順で送る。click は、その試験の物を渡す

/** 欄の中の at 字目を、マウスで押す。browser は、押した時と離した時にカーソルを置く。もう選んである字の上を、
 *  動かさずに押して離すと、どちらでも選んだままにし、click の event の後で外す。mousedown を止めれば、焦点も選んだ範囲も動かさない */
export function poke<T>(
  e: HTMLInputElement,
  click: (e: Element) => T,
  at = e.value.length,
  button = 0,
) {
  const mouse = (t: string) =>
    e.dispatchEvent(new MouseEvent(t, { bubbles: true, cancelable: true, detail: 1, button }));
  const put = () => {
    e.setSelectionRange(at, at);
  };
  const [a, b] = [e.selectionStart ?? 0, e.selectionEnd ?? 0];
  const on = document.activeElement === e && a < b && a <= at && at <= b;
  const free = mouse("mousedown");
  if (free && document.activeElement !== e) e.focus();
  if (free && !on) put();
  mouse("mouseup");
  if (free && !on) put();
  if (button) return; // 右の押しは、click にならない
  const done = click(e);
  if (free && on) put();
  return done;
}

/** 欄の横や上の字を押す。browser は、押した時に欄の焦点を外す。label の中の字なら、click の後で欄へ焦点を移し、click だけを送る */
export function pokeText<T>(root: Element | null, says: string, click: (e: Element) => T) {
  const at = [...(root?.querySelectorAll("*") ?? [])].find((e) =>
    [...e.childNodes].some((x) => x.nodeType === 3 && x.textContent?.trim() === says),
  );
  if (!at) throw new Error(`「${says}」が無い`);
  const label = at.closest("label");
  label?.addEventListener(
    "click",
    () => {
      label.control?.focus();
    },
    { once: true }, // 欄へ click を送るのは、happy-dom がする
  );
  const mouse = (t: string) => at.dispatchEvent(new MouseEvent(t, { bubbles: true, detail: 1 }));
  mouse("mousedown");
  (document.activeElement as HTMLElement | null)?.blur();
  mouse("mouseup");
  return click(at);
}
