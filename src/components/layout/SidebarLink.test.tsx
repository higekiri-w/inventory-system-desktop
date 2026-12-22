// src/components/layout/SidebarLink.test.tsx
//
// PR-1 (B1 nav fix, Codex P2-1): SidebarLink は全画面共通サイドバーの 1 リンクで、
// B1「全画面サイドバー active 消失」の核心バグ。TabsHeader だけでは共有 nav の退行を
// CI で取り逃がす (includeSearch を戻しても緑のまま通る) ため SidebarLink 単体で検証する。
// 設計: docs/plans/2026-05-22-tone-and-nav-fix.md PR-1
//
// 回帰検出力のため initialEntries に search params を必ず載せる (R2-1):
// activeOptions.includeSearch:false により search params 付き URL でも path 一致のみで
// active 判定されることを data-status="active" 属性で検証する (クラス hardcode は脆い)。

import { beforeEach, describe, it, expect } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  createRootRoute,
  createRoute,
  createRouter,
  createMemoryHistory,
  RouterProvider,
} from "@tanstack/react-router";
import { Search } from "lucide-react";

import { SidebarLink } from "./SidebarLink";
import { SidebarArea } from "./SidebarArea";
import { navigation } from "@/config/navigation";
import type { NavItem } from "@/config/navigation";
import { consumeMainNavScroll } from "@/lib/main-nav-scroll";

beforeEach(() => {
  consumeMainNavScroll();
});

// navigation.ts の在庫照会 NavItem (to: "/stock") 相当。単一 NavItem で十分 (20 項目は不要)。
const stockItem: NavItem = {
  id: "ui-06a",
  label: "在庫照会",
  title: "在庫照会",
  to: "/stock",
  icon: Search,
  status: "active",
};

const stockNavigationAreas = navigation.filter((area) => area.id === "other");
if (stockNavigationAreas.length !== 1) {
  throw new Error("other navigation area is required for SidebarLink tests");
}

function renderAt(initialPath: string, content = <SidebarLink item={stockItem} />) {
  const rootRoute = createRootRoute({
    component: () => content,
  });
  const indexRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/",
    component: () => null,
  });
  const stockRoute = createRoute({
    getParentRoute: () => rootRoute,
    path: "/stock",
    component: () => null,
  });
  const routeTree = rootRoute.addChildren([indexRoute, stockRoute]);
  const router = createRouter({
    routeTree,
    history: createMemoryHistory({ initialEntries: [initialPath] }),
  });
  return { router, ...render(<RouterProvider router={router} />) };
}

function renderStockNavigationAt(initialPath: string) {
  return renderAt(
    initialPath,
    <>
      {stockNavigationAreas.map((area) => (
        <SidebarArea key={area.id} area={area} />
      ))}
    </>,
  );
}

function expectOnlyActive(activeLabel: string, inactiveLabel: string) {
  expect(screen.getByRole("link", { name: activeLabel })).toHaveAttribute("aria-current", "page");
  expect(screen.getByRole("link", { name: inactiveLabel })).not.toHaveAttribute("aria-current");
}

describe("SidebarLink (PR-1 B1: search params 付き URL の active 維持)", () => {
  it("REQ-301: /stock?q=abc でもサイドバーリンクの active が維持される", async () => {
    renderAt("/stock?q=abc");

    const link = await screen.findByRole("link", { name: "在庫照会" });
    expect(link).toHaveAttribute("data-status", "active");
  });
});

describe("SidebarLink UI-12-D1: 同一 route の排他 active", () => {
  it("test_sidebarlink_ui12d1_low_stock_search_only_low_stock_entry_active", async () => {
    renderStockNavigationAt("/stock?status=low_stock");

    await screen.findByRole("link", { name: "在庫少一覧" });
    expectOnlyActive("在庫少一覧", "在庫照会");
  });

  it.each(["/stock", "/stock?status=all"])(
    "test_sidebarlink_ui12d1_plain_stock_only_inquiry_entry_active: %s",
    async (initialPath) => {
      renderStockNavigationAt(initialPath);

      await screen.findByRole("link", { name: "在庫照会" });
      expectOnlyActive("在庫照会", "在庫少一覧");
    },
  );

  it("test_sidebarlink_ui12d1_stockout_search_only_inquiry_entry_active", async () => {
    renderStockNavigationAt("/stock?status=stockout");

    await screen.findByRole("link", { name: "在庫照会" });
    expectOnlyActive("在庫照会", "在庫少一覧");
  });

  it("test_sidebarlink_ui12d1_low_stock_with_extra_search_params_only_low_stock_entry_active", async () => {
    renderStockNavigationAt("/stock?status=low_stock&q=%E6%AF%9B%E7%B3%B8");

    await screen.findByRole("link", { name: "在庫少一覧" });
    expectOnlyActive("在庫少一覧", "在庫照会");
  });

  it("test_sidebarlink_ui12d1_navigates_with_status_low_stock_search_only", async () => {
    const user = userEvent.setup();
    const { router } = renderStockNavigationAt("/");

    await user.click(await screen.findByRole("link", { name: "在庫少一覧" }));

    await waitFor(() => {
      expect(router.state.location.pathname).toBe("/stock");
      expect(router.state.location.search).toEqual({ status: "low_stock" });
    });
  });
});

describe("SidebarArea UI-12: 組の見出し", () => {
  it("UI-12: 見出しはほかの作業と今のレジの作業だけ", async () => {
    renderAt(
      "/",
      <>
        {navigation.map((area) => (
          <SidebarArea key={area.id} area={area} />
        ))}
      </>,
    );

    await screen.findByRole("link", { name: "ホーム" });
    expect(screen.getAllByRole("heading").map((heading) => heading.textContent)).toEqual([
      "ほかの作業",
      "今のレジの作業",
    ]);
    expect(screen.getAllByRole("link")).toHaveLength(24);
  });
});

describe("SidebarLink DSR-21: 現在地", () => {
  const expectCurrent = (link: HTMLElement) => {
    expect(link).toHaveAttribute("aria-current", "page");
    expect(link).toHaveClass("bg-foreground", "text-background", "font-semibold");
    expect(link.className).not.toMatch(/\bborder-l/);
  };
  const expectNotCurrent = (link: HTMLElement) => {
    expect(link).not.toHaveAttribute("aria-current");
    expect(link).not.toHaveClass("bg-foreground");
    expect(link).not.toHaveClass("font-semibold");
    expect(link).toHaveClass("text-base", "hover:underline");
    expect(link.className).not.toMatch(/\bborder-l/);
  };

  it("DSR-21: 現在地は黒の地で、左端の線を持たない（plain Link）", async () => {
    const active = renderAt("/stock");
    expectCurrent(await screen.findByRole("link", { name: "在庫照会" }));
    active.unmount();

    renderAt("/");
    expectNotCurrent(await screen.findByRole("link", { name: "在庫照会" }));
  });

  it("DSR-21: 現在地は黒の地で、左端の線を持たない（ActiveMatchSidebarLink）", async () => {
    renderStockNavigationAt("/stock?status=low_stock");

    expectCurrent(await screen.findByRole("link", { name: "在庫少一覧" }));
    expectNotCurrent(screen.getByRole("link", { name: "在庫照会" }));
  });
});

// plain <Link>（class をつなぐだけ）と ActiveMatchSidebarLink（単一の cn() で merge）で、
// 現在地の見た目が分かれないことを見る（L3 round 2 (iv) FAIL の再発防止）。
describe("SidebarLink Scope 7: 現在地の経路 parity", () => {
  it("(a) plain Link は active で border-foreground を持ち border-transparent を持たない", async () => {
    renderAt("/stock");
    const activeLink = await screen.findByRole("link", { name: "在庫照会" });
    expect(activeLink).toHaveClass("border-foreground");
    expect(activeLink).not.toHaveClass("border-transparent");
  });

  it("(b) plain Link は inactive で border-transparent を持つ", async () => {
    renderAt("/");
    const inactiveLink = await screen.findByRole("link", { name: "在庫照会" });
    expect(inactiveLink).toHaveClass("border-transparent");
  });

  it("(c) parity oracle: plain Link active と ActiveMatchSidebarLink active の class 集合の全部が一致する", async () => {
    // cn() の merge で消える class があれば、つなぐだけの経路では二重に残り、集合がずれる
    const classes = (link: HTMLElement) => link.className.split(/\s+/).sort();
    const plainRender = renderAt("/stock");
    const plainActive = classes(await screen.findByRole("link", { name: "在庫照会" }));
    plainRender.unmount();

    renderStockNavigationAt("/stock?status=low_stock");
    const activeMatch = classes(await screen.findByRole("link", { name: "在庫少一覧" }));

    expect(plainActive).toEqual(activeMatch);
  });
});

describe("DSR-17 D-C main navigation scroll marker", () => {
  it("T3: marks the plain Link destination href", async () => {
    const user = userEvent.setup();
    renderAt("/");

    await user.click(await screen.findByRole("link", { name: "在庫照会" }));

    expect(consumeMainNavScroll()).toBe("/stock");
  });

  it("T3: marks the ActiveMatchSidebarLink destination including search", async () => {
    const user = userEvent.setup();
    renderStockNavigationAt("/");

    await user.click(await screen.findByRole("link", { name: "在庫少一覧" }));

    expect(consumeMainNavScroll()).toBe("/stock?status=low_stock");
  });
});

// UI backlog batch A (SPEC-UIPOLA-D3 / Matrix C1): UI_TECH_STACK.md §5.4 系統① focus ring
// (52 §52.1) を focusable link (active/inactive) へ付与し、pending は非 focusable のまま。
describe("SidebarLink UI-11b batch A: focus ring (UI_TECH_STACK §5.4 系統①)", () => {
  const inactiveRingClasses = [
    "focus-visible:border-ring",
    "focus-visible:ring-[3px]",
    "focus-visible:ring-ring/50",
  ];
  // 黒の地の上では透過の ring が見えにくいので、現在地は不透明にする（DSR-21）
  const activeRingClasses = [
    "focus-visible:border-ring",
    "focus-visible:ring-[3px]",
    "focus-visible:ring-ring",
  ];

  it("test_sidebarlink_batcha_activematch_active_entry_has_focus_ring", async () => {
    renderStockNavigationAt("/stock?status=low_stock");

    const link = await screen.findByRole("link", { name: "在庫少一覧" });
    expect(link).toHaveAttribute("data-status", "active");
    activeRingClasses.forEach((className) => {
      expect(link).toHaveClass(className);
    });
  });

  it("test_sidebarlink_batcha_activematch_inactive_entry_has_focus_ring", async () => {
    renderStockNavigationAt("/stock?status=low_stock");

    const link = await screen.findByRole("link", { name: "在庫照会" });
    expect(link).not.toHaveAttribute("data-status", "active");
    inactiveRingClasses.forEach((className) => {
      expect(link).toHaveClass(className);
    });
  });

  it("test_sidebarlink_batcha_plain_link_active_entry_has_focus_ring", async () => {
    renderAt("/stock?q=abc");

    const link = await screen.findByRole("link", { name: "在庫照会" });
    expect(link).toHaveAttribute("data-status", "active");
    activeRingClasses.forEach((className) => {
      expect(link).toHaveClass(className);
    });
  });

  it("test_sidebarlink_batcha_plain_link_inactive_entry_has_focus_ring", async () => {
    renderAt("/");

    const link = await screen.findByRole("link", { name: "在庫照会" });
    expect(link).not.toHaveAttribute("data-status", "active");
    inactiveRingClasses.forEach((className) => {
      expect(link).toHaveClass(className);
    });
  });

  it("test_sidebarlink_batcha_pending_entry_stays_non_focusable_without_focus_ring", () => {
    const pendingItem: NavItem = {
      id: "ui-batcha-pending-synthetic",
      label: "未実装機能",
      title: "未実装機能",
      to: null,
      icon: Search,
      status: "pending",
    };
    render(<SidebarLink item={pendingItem} />);

    const pendingLink = screen.getByRole("link", { name: /未実装機能/ });
    expect(pendingLink).toHaveAttribute("tabindex", "-1");
    expect(pendingLink).toHaveAttribute("aria-disabled", "true");
    [...activeRingClasses, ...inactiveRingClasses].forEach((className) => {
      expect(pendingLink).not.toHaveClass(className);
    });
  });
});
