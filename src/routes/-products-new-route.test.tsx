import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { act, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { routeTree } from "@/routeTree.gen";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTitle: vi.fn().mockResolvedValue(undefined) }),
}));

vi.mock("@/features/products/ProductFormPage", () => ({
  ProductFormPage: ({ reregister }: { reregister?: object }) => (
    <div>
      <h1>商品登録の画面</h1>
      <output>{JSON.stringify(reregister ?? null)}</output>
    </div>
  ),
}));

describe("products new route（51 §7.2・UI-01b-D27、Test Plan reregister_prefill）", () => {
  it("REQ-101 / REQ-907: 再登録は商品キーと店内コード（先頭の 0 を保つ）が 2 つそろったときだけ渡し、欄の値は search で受けない", async () => {
    const router = createRouter({
      routeTree,
      history: createMemoryHistory({ initialEntries: ["/products/new"] }),
    });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <RouterProvider router={router} />
      </QueryClientProvider>,
    );
    expect(await screen.findByRole("heading", { name: "商品登録の画面" })).toBeInTheDocument();
    expect(screen.getByText("null")).toBeInTheDocument();

    // 「復元の後に直す品」の一覧の「□□ を登録し直す」と同じ移動
    await act(() =>
      router.navigate({
        to: "/products/new",
        search: { reregisterCode: "0490000000024", reregisterInstore: "0240200001001" },
      }),
    );
    expect(
      await screen.findByText('{"productCode":"0490000000024","instoreCode":"0240200001001"}'),
    ).toBeInTheDocument();

    // 片方だけでは再登録として開かない
    await act(() =>
      router.navigate({ to: "/products/new", search: { reregisterCode: "0490000000024" } }),
    );
    expect(await screen.findByText("null")).toBeInTheDocument();

    // 手書きの URL の欄の値（前の版の `reregisterJan`、品名など）は画面へ届かない
    const direct = createRouter({
      routeTree,
      history: createMemoryHistory({
        initialEntries: [
          `/products/new?reregisterCode=${encodeURIComponent('"0490000000024"')}&reregisterInstore=${encodeURIComponent('"0240200001001"')}&reregisterJan=${encodeURIComponent('"01234565"')}&name=${encodeURIComponent('"毛糸"')}`,
        ],
      }),
    });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <RouterProvider router={direct} />
      </QueryClientProvider>,
    );
    expect(
      await screen.findAllByText('{"productCode":"0490000000024","instoreCode":"0240200001001"}'),
    ).toHaveLength(1);
  });
});
