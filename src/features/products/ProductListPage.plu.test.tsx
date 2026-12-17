// src/features/products/ProductListPage.plu.test.tsx
//
// REQ-103 / 50 §50.4・§50.7・UI-01a-D10〜D12、51 UI-01b-D2（Test Plan plu_filter の画面の側）:
// 「レジ」の列と 3 択、絞り込みの解除、商品修正の戻り先での条件の往復。

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { commands, type ProductSearchQuery, type ProductWithRelations } from "@/lib/bindings";
import { parseProductListSearchFromReturnTo } from "./lib/return-to";
import { makeMockProductWithRelations } from "./lib/test-fixtures";
import { ProductListPage } from "./ProductListPage";
import type { ProductListSearch } from "./search";

vi.mock("@tanstack/react-router", () => ({
  Link: ({
    to,
    params,
    search,
    children,
  }: {
    to: string;
    params?: Record<string, string>;
    search?: Record<string, string>;
    children: ReactNode;
  }) => {
    const resolvedTo = params?.code !== undefined ? to.replace("$code", params.code) : to;
    const query =
      search?.returnTo !== undefined ? `?returnTo=${encodeURIComponent(search.returnTo)}` : "";
    return <a href={`${resolvedTo}${query}`}>{children}</a>;
  },
}));
vi.mock("@/lib/page-scroll", () => ({ scrollPageToTop: vi.fn() }));
vi.mock("@/lib/bindings", () => ({
  commands: { searchProducts: vi.fn(), listDepartments: vi.fn(), getInstoreBarcodes: vi.fn() },
}));

const mockSearch = vi.mocked(commands.searchProducts);

function page(items: ProductWithRelations[]) {
  return {
    status: "ok" as const,
    data: { items, total_count: items.length, page: 1, per_page: 50 },
  };
}

const ON = makeMockProductWithRelations({ product_code: "ON-1", plu_target: true });
const OFF = makeMockProductWithRelations({ product_code: "OFF-1", plu_target: false });

function Harness({ initial }: { initial: ProductListSearch }) {
  const [search, setSearch] = useState<ProductListSearch>(initial);
  return <ProductListPage search={search} onSearchChange={setSearch} />;
}

function renderPage(initial: ProductListSearch) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: Number.POSITIVE_INFINITY } },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <Harness initial={initial} />
    </QueryClientProvider>,
  );
}

function rowOf(code: string) {
  const found = screen.getByText(code, { selector: "span" }).closest("tr");
  if (found === null) throw new Error(`${code} の行がありません`);
  return found;
}

function lastPayload(): ProductSearchQuery | undefined {
  const calls = mockSearch.mock.calls;
  return calls.length === 0 ? undefined : calls[calls.length - 1][0];
}

beforeEach(() => {
  mockSearch.mockReset();
  vi.mocked(commands.listDepartments).mockResolvedValue({ status: "ok", data: [] });
});

describe("plu_filter（D-189、50 §50.4）", () => {
  it("REQ-103 / UI-01a-D10: 「レジ」の列の文字が plu_target と一致する", async () => {
    mockSearch.mockResolvedValue(page([ON, OFF]));
    renderPage({});
    await screen.findByText("ON-1", { selector: "span" });
    expect(within(rowOf("ON-1")).getByText("載せる")).toBeInTheDocument();
    expect(within(rowOf("OFF-1")).getByText("載せない")).toBeInTheDocument();
  });

  it("REQ-103 / UI-01a-D11: 3 択が null・true・false を送り、旧い plu=pending は「すべて」として読む", async () => {
    mockSearch.mockResolvedValue(page([ON, OFF]));
    renderPage({ plu: "pending" } as unknown as ProductListSearch);
    await screen.findByText("ON-1", { selector: "span" });
    const group = screen.getByRole("group", { name: "レジ" });
    expect(group).toHaveAttribute(
      "aria-labelledby",
      screen.getByText("レジ", { selector: "span" }).id,
    );
    expect(within(group).getByRole("button", { name: "すべて" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(lastPayload()?.plu_target).toBeNull();
    for (const [name, expected] of [
      ["載せる", true],
      ["載せない", false],
    ] as const) {
      fireEvent.click(within(group).getByRole("button", { name }));
      await waitFor(() => {
        expect(lastPayload()?.plu_target).toBe(expected);
      });
    }
    // 「すべて」は最初の（plu=pending を読んだ）検索と同じ条件で、null の結果を使う
    fireEvent.click(within(group).getByRole("button", { name: "すべて" }));
    expect(within(group).getByRole("button", { name: "すべて" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(await screen.findByText("OFF-1", { selector: "span" })).toBeInTheDocument();
    expect(mockSearch.mock.calls.map(([query]) => query.plu_target)).toEqual([null, true, false]);
  });

  it("REQ-103 / UI-01a-D12・50 §50.7: 「レジ」だけで 0 件のとき「絞り込みを解除」が出て、押すと全件に戻り並びと表示件数を保つ", async () => {
    mockSearch.mockImplementation((query) =>
      Promise.resolve(page(query.plu_target === false ? [] : [ON, OFF])),
    );
    renderPage({ plu: "off", sort: "name", dir: "desc", perPage: 200 });
    const reset = await screen.findByRole("button", { name: "絞り込みを解除" });
    fireEvent.click(reset);
    await screen.findByText("OFF-1", { selector: "span" });
    expect(lastPayload()).toMatchObject({
      plu_target: null,
      sort_key: "Name",
      sort_order: "Desc",
      per_page: 200,
    });
  });

  it("REQ-103 / UI-01b-D2: 商品修正の戻り先が plu=off を運び、戻ると同じ条件で読み直し、設定を変えた品は一覧から消える", async () => {
    mockSearch.mockResolvedValue(page([OFF]));
    const first = renderPage({ plu: "off" });
    const edit = within(await screen.findByRole("row", { name: /OFF-1/ })).getByRole("link", {
      name: "修正",
    });
    const returnTo = new URL(
      edit.getAttribute("href") ?? "",
      "http://inventory.local",
    ).searchParams.get("returnTo");
    expect(returnTo).toContain("plu=off");
    const back = parseProductListSearchFromReturnTo(returnTo ?? "");
    expect(back.plu).toBe("off");
    first.unmount();

    // 商品修正で「載せる」に変えて保存し、同じ条件の一覧へ戻る
    mockSearch.mockResolvedValue(page([]));
    renderPage(back);
    expect(await screen.findByText("該当する商品がありません")).toBeInTheDocument();
    expect(screen.queryByText("OFF-1", { selector: "span" })).not.toBeInTheDocument();
    expect(lastPayload()?.plu_target).toBe(false);
  });
});
