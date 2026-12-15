import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  Link,
  RouterContextProvider,
  RouterProvider,
} from "@tanstack/react-router";
import {
  act,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { WindowCloseDialog } from "@/components/layout/WindowCloseDialog";
import { UnsavedChangesDialog } from "@/components/patterns/UnsavedChangesDialog";
import { consumeMainNavScroll, markMainNavScroll } from "@/lib/main-nav-scroll";
import { getWindowCloseGuardKinds, requestWindowClose } from "@/lib/window-close-guard";
import { useUnsavedChangesWarning } from "./useUnsavedChangesWarning";

function DirtyPage() {
  const warning = useUnsavedChangesWarning(true);
  return (
    <>
      <Link to={"/next" as never}>移動する</Link>
      <UnsavedChangesDialog warning={warning} />
    </>
  );
}

type GuardArgs = Parameters<typeof useUnsavedChangesWarning>;

function Receipt({ args }: { args: GuardArgs }) {
  const warning = useUnsavedChangesWarning(...args);
  return (
    <>
      <input aria-label="数量" defaultValue="9" />
      <UnsavedChangesDialog warning={warning} />
      <WindowCloseDialog />
    </>
  );
}

function renderReceipt(...args: GuardArgs) {
  const history = createMemoryHistory({ initialEntries: ["/"] });
  const router = createRouter({ routeTree: createRootRoute(), history });
  const page = (args: GuardArgs) => (
    <RouterContextProvider router={router}>
      <Receipt args={args} />
    </RouterContextProvider>
  );
  const { rerender } = render(page(args));
  fireEvent.change(screen.getByLabelText("数量"), { target: { value: "8" } });
  async function move(...paths: string[]) {
    await act(async () => {
      for (const path of paths) {
        markMainNavScroll(path);
        history.push(path);
      }
      await Promise.resolve();
    });
  }
  function update(...args: GuardArgs) {
    rerender(page(args));
  }
  return { history, move, update };
}

function overlay() {
  const element = document.querySelector('[data-slot="dialog-overlay"]');
  if (!element) throw new Error("dialog-overlay not found");
  return element;
}

describe("UI-02 / UI-USW-D1〜5 入庫の移動確認（TD-1460）", () => {
  it("保存中に状態が変わっても最初の行先だけに一度進む", async () => {
    const user = userEvent.setup();
    let finish!: () => void;
    const saved = new Promise<void>((resolve) => {
      finish = resolve;
    });
    const save = vi.fn(() => saved);
    const { history, move, update } = renderReceipt(true, "draft-dirty", { save });
    const moved = vi.fn();
    history.subscribe(moved);
    await move("/first?q=1", "/second");
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("最後に保存した後の変更だけ");
    expect(
      within(dialog)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual(["保存して移動", "編集を続ける", "破棄して移動"]);
    expect(screen.getByRole("button", { name: "編集を続ける" })).toHaveFocus();
    const button = screen.getByRole("button", { name: "保存して移動" });
    fireEvent.click(button);
    expect(button).toBeDisabled();
    fireEvent.click(button);
    update(true, "draft-saving", { save: null });
    expect(getWindowCloseGuardKinds()).toEqual(["draft-saving"]);
    for (const action of within(dialog).getAllByRole("button")) expect(action).toBeDisabled();
    act(() => {
      expect(requestWindowClose()).toBe(true);
    });
    const wait = within(screen.getByRole("alertdialog")).getByRole("button", { name: "待つ" });
    expect(wait).toHaveFocus();
    await user.click(wait);
    expect(screen.getByRole("dialog")).toBe(dialog);
    await user.keyboard("{Escape}");
    await user.click(overlay());
    await move("/third");
    update(false, "draft-dirty", { save: null });
    await move("/fourth");
    expect(dialog).toBeInTheDocument();
    expect(moved).not.toHaveBeenCalled();
    expect(save).toHaveBeenCalledTimes(1);
    await act(async () => {
      finish();
      await saved;
    });
    expect(moved).toHaveBeenCalledTimes(1);
    expect(history.location.href).toBe("/first?q=1");
    expect(consumeMainNavScroll()).toBe("/first?q=1");
  });

  it("保存失敗時は元の移動を取り消し、入力を保って別の行先を選び直せる", async () => {
    const user = userEvent.setup();
    const save = vi.fn().mockRejectedValueOnce(new Error("保存失敗")).mockResolvedValue(undefined);
    const { history, move } = renderReceipt(true, "dirty", { save });
    await move("/first");
    expect(screen.getByRole("dialog")).toHaveTextContent("すべて");
    await user.click(screen.getByRole("button", { name: "保存して移動" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByLabelText("数量")).toHaveValue("8");
    expect(history.location.pathname).toBe("/");
    expect(consumeMainNavScroll()).toBeUndefined();
    await move("/second");
    await user.click(screen.getByRole("button", { name: "保存して移動" }));
    expect(history.location.pathname).toBe("/second");
    expect(consumeMainNavScroll()).toBe("/second");
    expect(save).toHaveBeenCalledTimes(2);
  });

  it("終了確認を閉じても移動は保留し、Esc・外側・編集続行は入力に戻す。空なら保存できない", async () => {
    const user = userEvent.setup();
    const { history, move } = renderReceipt(true, "draft-dirty", { save: null });
    await move("/first");
    const dialog = screen.getByRole("dialog");
    expect(screen.queryByRole("button", { name: "保存して移動" })).not.toBeInTheDocument();
    act(() => {
      expect(requestWindowClose()).toBe(true);
    });
    const close = screen.getByRole("alertdialog");
    await user.click(within(close).getByRole("button", { name: "編集を続ける" }));
    expect(screen.getByRole("dialog")).toBe(dialog);
    expect(history.location.pathname).toBe("/");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(consumeMainNavScroll()).toBeUndefined();
    await move("/second");
    await user.click(overlay());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(consumeMainNavScroll()).toBeUndefined();
    await move("/third");
    await user.click(screen.getByRole("button", { name: "編集を続ける" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByLabelText("数量")).toHaveValue("8");
    expect(history.location.pathname).toBe("/");
    expect(consumeMainNavScroll()).toBeUndefined();
    await move("/last");
    await user.click(screen.getByRole("button", { name: "破棄して移動" }));
    expect(history.location.pathname).toBe("/last");
    expect(consumeMainNavScroll()).toBe("/last");
  });

  it("保存結果が不明なら確認を促し、通常の保存中は待つ。保存済みなら確認なしで移動する", async () => {
    const user = userEvent.setup();
    const save = vi.fn();
    const { history, move, update } = renderReceipt(true, "draft-unknown", { save });
    await move("/first");
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent("保存結果を確認できません");
    expect(dialog).toHaveTextContent("下書きの保存を再試行");
    expect(within(dialog).getAllByRole("button")).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "編集を続ける" }));
    update(true, "draft-saving", { save: null });
    await move("/second");
    expect(screen.getByRole("alertdialog")).toHaveTextContent("待つ");
    update(false, "draft-dirty", { save: null });
    await waitFor(() => {
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });
    expect(history.location.pathname).toBe("/");
    expect(save).not.toHaveBeenCalled();
    await move("/last");
    expect(history.location.pathname).toBe("/last");
    expect(consumeMainNavScroll()).toBe("/last");
  });
});

// useUnsavedChangesWarning.test.tsx は useBlocker を mock する hook の分岐の unit test。
// ここでは実 router と memory history で library の離脱防止そのものを確かめる。
describe("useUnsavedChangesWarning with a real router (UI-12/UI-USW-D1/D2)", () => {
  it.each([
    { kind: "draft-saving", saved: true },
    { kind: "draft-saving", saved: false },
    { kind: "receipt-committing", saved: false },
    { kind: "draft-dirty", saved: true },
    { kind: "draft-unknown", saved: true },
  ] as const)(
    "UI-USW-D1/D5: $kind の終了後、再編集で古い移動先が復活しない（保存成功 $saved）",
    async ({ kind, saved }) => {
      const history = createMemoryHistory({ initialEntries: ["/"] });
      const router = createRouter({ routeTree: createRootRoute(), history });
      const { result, rerender } = renderHook(
        (props: Parameters<typeof useUnsavedChangesWarning>) => useUnsavedChangesWarning(...props),
        {
          initialProps: [true, kind],
          wrapper: ({ children }) => (
            <RouterContextProvider router={router}>{children}</RouterContextProvider>
          ),
        },
      );

      async function tryNavigation(path: string) {
        markMainNavScroll(path);
        await act(async () => {
          history.push(path);
          await Promise.resolve();
        });
        await waitFor(() => {
          expect(result.current.isBlocked).toBe(true);
        });
      }

      await tryNavigation("/other");
      expect(history.location.pathname).toBe("/");
      if (kind === "draft-unknown")
        expect(result.current.description).toContain("保存結果を確認できません");
      if (saved) {
        rerender([false, "draft-dirty"]);
        expect(result.current.isBlocked).toBe(false);
      }
      rerender([true, "draft-dirty"]);
      await waitFor(() => {
        expect(result.current.isBlocked).toBe(false);
      });
      expect(consumeMainNavScroll()).toBeUndefined();
      await act(async () => {
        result.current.discardAndProceed();
        await Promise.resolve();
      });
      expect(history.location.pathname).toBe("/");

      await tryNavigation("/next");
      act(result.current.discardAndProceed);
      await waitFor(() => {
        expect(history.location.pathname).toBe("/next");
      });
      expect(consumeMainNavScroll()).toBe("/next");
    },
  );

  it("UI-USW-D1/D2 T18: 実 router と memory history で dirty の遷移を保留し、取消で留まり、続行で移動する", async () => {
    const user = userEvent.setup();
    const rootRoute = createRootRoute();
    const router = createRouter({
      routeTree: rootRoute.addChildren([
        createRoute({ getParentRoute: () => rootRoute, path: "/", component: DirtyPage }),
        createRoute({
          getParentRoute: () => rootRoute,
          path: "/next",
          component: () => <h1>移動先</h1>,
        }),
      ]),
      history: createMemoryHistory({ initialEntries: ["/"] }),
    });
    render(<RouterProvider router={router} />);

    await user.click(await screen.findByRole("link", { name: "移動する" }));
    expect(await screen.findByText("編集内容が保存されていません")).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/");

    await user.click(screen.getByRole("button", { name: "編集を続ける" }));
    await waitFor(() => {
      expect(screen.queryByText("編集内容が保存されていません")).not.toBeInTheDocument();
    });
    expect(router.state.location.pathname).toBe("/");

    await user.click(screen.getByRole("link", { name: "移動する" }));
    await user.click(await screen.findByRole("button", { name: "破棄して移動" }));
    expect(await screen.findByRole("heading", { name: "移動先" })).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/next");
  });
});
