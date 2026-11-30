import { useEffect, useRef, useState, type ReactNode } from "react";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { ContextMenu } from "radix-ui";
import { toast } from "sonner";

/// UI-12 / UI-CTX-D1〜D4: 文字の欄の右クリックの自前の小さなメニュー（切り取り・コピー・貼り付け・すべて選択）。
/// 欄の外では何も出さず、WebView2 の既定のメニューは document の contextmenu で常に止める。
/// 設計: docs/UI_TECH_STACK.md §6.13、docs/decision-log.md D-171・D-177

type TextField = HTMLInputElement | HTMLTextAreaElement;
type Action = "cut" | "copy" | "paste" | "selectAll";
interface Target {
  field: TextField;
  readOnly: boolean;
  selected: boolean;
}

// UI-CTX-D2: input の型が未指定（"text"）・text・search・number だけが文字の欄。date・month・time ほかは欄の外
const TEXT_INPUT_TYPES = new Set(["text", "search", "number"]);

// ponytail: 文字の欄は HTMLTextAreaElement と D2 の型の HTMLInputElement だけ。contentEditable を使う画面が出たらその判定を足す
function textFieldOf(target: EventTarget): TextField | null {
  const isField =
    target instanceof HTMLTextAreaElement ||
    (target instanceof HTMLInputElement && TEXT_INPUT_TYPES.has(target.type));
  // 無効の fieldset から継ぐ状態も外にする（happy-dom の :disabled は継がないので closest でも見る）
  // ponytail: 無効の fieldset の最初の legend の中の欄（仕様では有効）も外に倒す。そこに欄を置く画面が出たら legend を除く
  if (!isField) return null;
  return target.closest(":disabled, fieldset:disabled") ? null : target;
}

// UI-CTX-D1: Chromium は touch・pen の長押しの後に contextmenu を送る（PointerEvent の pointerType、
// または touch 互換の MouseEvent の sourceCapabilities）。pen のボタン（button 2）の右クリックは通す
function fromLongPress(event: MouseEvent): boolean {
  const { pointerType, sourceCapabilities } = event as MouseEvent & {
    pointerType?: string;
    sourceCapabilities?: { firesTouchEvents: boolean } | null;
  };
  return (
    sourceCapabilities?.firesTouchEvents === true ||
    pointerType === "touch" ||
    (pointerType === "pen" && event.button !== 2)
  );
}

function hasSelection(field: TextField): boolean {
  // 数字の欄は selectionStart が null なので getSelection() で読む（P2 の実測、repo 外の回答台帳 TD-913）
  if (field.selectionStart === null) return (window.getSelection()?.toString() ?? "") !== "";
  return field.selectionStart !== field.selectionEnd;
}

async function paste(field: TextField) {
  let text = "";
  try {
    // Rust 側で読む（navigator.clipboard.readText は WebView2 の許可の窓を出す。D-177）
    text = await readText();
  } catch {
    // 空・画像だけのクリップボードでも reject する（arboard の ContentNotAvailable。TD-958）。下の空の文字と同じに扱う
  }
  // 空の文字だけのときも読めないときと同じ知らせを出し、欄は変えない（TD-967）
  if (text === "") {
    toast.error(
      "貼り付ける文字がありません。貼り付けたい文字をコピーしてから、もう一度お試しください。",
      {
        id: "text-field-paste-error",
        duration: 8000,
      },
    );
    return;
  }
  // 読みの間に別の欄へ移っていたら、どちらの欄も変えない
  if (document.activeElement === field) {
    // insertText は input event を出すので React の onChange・maxLength・元に戻すの履歴に届く
    // eslint-disable-next-line @typescript-eslint/no-deprecated -- 欄の state・元に戻すの履歴に届く代わりの標準 API が無い（UI-CTX-D3）
    document.execCommand("insertText", false, text);
  }
}

const ITEMS: { action: Action; label: string }[] = [
  { action: "cut", label: "切り取り" },
  { action: "copy", label: "コピー" },
  { action: "paste", label: "貼り付け" },
  { action: "selectAll", label: "すべて選択" },
];

export function TextFieldContextMenu({ children }: { children: ReactNode }) {
  // 控えた欄。開いてから onCloseAutoFocus が走るまで（閉じる動きの間も）null でない
  const [target, setTarget] = useState<Target | null>(null);
  const actionRef = useRef<Action | null>(null);
  // 閉じる動きの間（onOpenChange(false) の後）は項目の onSelect を受けない
  const openRef = useRef(false);
  const composingRef = useRef(false);
  // 閉じかけに右クリックした欄と位置（TD-974・TD-977）。閉じ切った後にその欄で開き直す
  const reopenRef = useRef<{ field: TextField; x: number; y: number } | null>(null);

  useEffect(() => {
    // bubble で付ける（capture だと Radix の Trigger が先に defaultPrevented を見て開かない）
    const block = (event: MouseEvent) => {
      event.preventDefault();
    };
    document.addEventListener("contextmenu", block);
    return () => {
      document.removeEventListener("contextmenu", block);
    };
  }, []);

  useEffect(() => {
    // 前の控えが消えてから、同じ contextmenu の経路で開く（閉じかけのメニューを開き直すと元の欄の横に残る。H1）
    // ponytail: caret は click の位置に移らず、その欄の前の選択のまま開く。L3 で困るという報告が出たら click の位置に caret を置く
    const reopen = reopenRef.current;
    if (target || !reopen) return;
    reopenRef.current = null;
    reopen.field.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        button: 2,
        clientX: reopen.x,
        clientY: reopen.y,
      }),
    );
  }, [target]);

  const disabled: Record<Action, boolean> = {
    cut: !target || target.readOnly || !target.selected,
    copy: !target?.selected,
    paste: !target || target.readOnly,
    selectAll: false,
  };

  return (
    <ContextMenu.Root onOpenChange={(open) => (openRef.current = open)}>
      <ContextMenu.Trigger
        asChild
        onContextMenu={(event) => {
          const field = textFieldOf(event.target);
          const usable = field && !composingRef.current && !fromLongPress(event.nativeEvent);
          // Radix の open を飛ばす（defaultPrevented なら開かない）。メニューが生きている間は開き直さない
          if (target || !usable) {
            // 項目を選ばずに閉じかけたメニューのときだけ、右クリックした欄（同じ欄も。TD-977）を控えて閉じ切った後に開く（TD-974）
            reopenRef.current =
              target && usable && !openRef.current && !actionRef.current
                ? { field, x: event.clientX, y: event.clientY }
                : null;
            event.preventDefault();
            return;
          }
          // 数字の欄の選択は focus の欄の getSelection() で読むので、先にその欄へ focus を置く（遅く届いた右クリックで前の欄の選択を読まない）
          field.focus({ preventScroll: true });
          setTarget({ field, readOnly: field.readOnly, selected: hasSelection(field) });
        }}
      >
        <div
          className="contents"
          onCompositionStart={() => (composingRef.current = true)}
          onCompositionEnd={() => (composingRef.current = false)}
        >
          {children}
        </div>
      </ContextMenu.Trigger>
      {/* touch・pen の長押しは onContextMenu を通らずに開くので、欄を控えたときだけ描く */}
      {target && (
        <ContextMenu.Portal>
          <ContextMenu.Content
            data-slot="text-field-context-menu"
            className="z-50 max-h-(--radix-context-menu-content-available-height) min-w-[8rem] origin-(--radix-context-menu-content-transform-origin) overflow-x-hidden overflow-y-auto rounded-md border bg-popover p-1 text-popover-foreground shadow-md data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-95 data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-95"
            onCloseAutoFocus={(event) => {
              // Radix は閉じるとき欄に select() をかけるので止め、focus だけを戻して控えた操作を打つ
              event.preventDefault();
              const field = reopenRef.current?.field ?? target.field;
              const action = actionRef.current;
              actionRef.current = null;
              setTarget(null);
              // 開き直す欄へ移る前に元の欄へ戻し、blur で保存する欄が「欄から離れた」blur を受けるようにする
              target.field.focus();
              field.focus();
              if (action === "selectAll") field.select();
              else if (action === "paste") void paste(field);
              // eslint-disable-next-line @typescript-eslint/no-deprecated -- 欄の選択の切り取り・コピーの代わりの標準 API が無い（UI-CTX-D3）
              else if (action) document.execCommand(action);
            }}
          >
            {ITEMS.map(({ action, label }) => (
              <ContextMenu.Item
                key={action}
                disabled={disabled[action]}
                // 開いている間は focus が menuitem に引き戻されるので、ここでは控えるだけ。閉じかけの Enter は捨てる
                onSelect={() => {
                  if (openRef.current) actionRef.current = action;
                }}
                className="relative flex w-full cursor-default items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-hidden select-none focus:bg-accent focus:text-accent-foreground focus:ring-[3px] focus:ring-ring focus:ring-inset data-[disabled]:pointer-events-none data-[disabled]:opacity-50"
              >
                {label}
              </ContextMenu.Item>
            ))}
          </ContextMenu.Content>
        </ContextMenu.Portal>
      )}
    </ContextMenu.Root>
  );
}
