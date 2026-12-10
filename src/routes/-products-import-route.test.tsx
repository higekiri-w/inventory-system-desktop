import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory, createRouter, RouterProvider } from "@tanstack/react-router";
import { act, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { routeTree } from "@/routeTree.gen";

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ setTitle: vi.fn().mockResolvedValue(undefined) }),
}));

vi.mock("@/features/products/ProductImportPage", () => ({
  ProductImportPage: ({ fixJan }: { fixJan?: object }) => (
    <div>
      <h1>商品の取込みの画面</h1>
      <output>{JSON.stringify(fixJan ?? null)}</output>
    </div>
  ),
}));

describe("products import route（UI-01c-D19、68 §68.4、TD-1281）", () => {
  it("REQ-907: 直接開くと品を渡さず、「復元の後に直す品」の一覧からの移動では商品キー（先頭の 0 を保つ）と品名を画面へ渡す", async () => {
    const router = createRouter({
      routeTree,
      history: createMemoryHistory({ initialEntries: ["/products/import"] }),
    });
    render(
      <QueryClientProvider client={new QueryClient()}>
        <RouterProvider router={router} />
      </QueryClientProvider>,
    );
    expect(await screen.findByRole("heading", { name: "商品の取込みの画面" })).toBeInTheDocument();
    expect(screen.getByText("null")).toBeInTheDocument();

    // 一覧の「商品 CSV で入れ直す」と同じ移動
    await act(() =>
      router.navigate({
        to: "/products/import",
        search: { fixJanCode: "0490000000024", fixJanName: "毛糸 白" },
      }),
    );
    expect(
      await screen.findByText('{"productCode":"0490000000024","name":"毛糸 白"}'),
    ).toBeInTheDocument();
  });
});
