import { describe, expect, it } from "vitest";
import { navigation } from "./navigation";

describe("navigation config UI-12", () => {
  // 期待値は、3 つの組に並べ替える前の navigation.ts から写す
  const ENTRIES = [
    { id: "ui-00", label: "ホーム", title: "ホーム", to: "/" },
    { id: "ui-07", label: "売上データ取込み", title: "売上データ取込み", to: "/csv-import" },
    { id: "ui-09a", label: "日次売上", title: "日次売上", to: "/reports/daily" },
    {
      id: "ui-06a",
      label: "在庫照会",
      title: "在庫照会",
      to: "/stock",
      activeMatch: { searchKey: "status", isNot: "low_stock" },
    },
    { id: "ui-09b", label: "月次売上", title: "月次売上", to: "/reports/monthly" },
    { id: "ui-09c", label: "レシートの控え", title: "レシートの控え", to: "/reports/receipts" },
    { id: "ui-01a", label: "商品検索・一覧", title: "商品検索・一覧", to: "/products" },
    { id: "ui-01b-new", label: "商品登録", title: "商品登録", to: "/products/new" },
    { id: "ui-01c", label: "一括インポート", title: "一括インポート", to: "/products/import" },
    { id: "ui-08", label: "PLU書出し", title: "PLU書出し", to: "/products/plu-export" },
    { id: "ui-14", label: "一括価格改定", title: "一括価格改定", to: "/products/price-revision" },
    { id: "ui-02", label: "入庫記録", title: "入庫記録", to: "/inventory/receiving" },
    { id: "ui-03", label: "返品・交換", title: "返品・交換", to: "/inventory/return" },
    { id: "ui-04", label: "手動販売出庫", title: "手動販売出庫", to: "/inventory/manual-sale" },
    { id: "ui-05", label: "廃棄・破損", title: "廃棄・破損", to: "/inventory/disposal" },
    {
      id: "ui-16",
      label: "詰め替え・切り分け",
      title: "詰め替え・切り分け",
      to: "/inventory/transfer",
    },
    { id: "ui-02b-05b", label: "入出庫履歴", title: "入出庫履歴", to: "/inventory/records" },
    { id: "ui-06d", label: "在庫の履歴", title: "在庫の履歴", to: "/inventory/history" },
    {
      id: "ui-06b",
      label: "在庫少一覧",
      title: "在庫少一覧",
      to: "/stock",
      search: { status: "low_stock" },
      activeMatch: { searchKey: "status", is: "low_stock" },
    },
    { id: "ui-10", label: "棚卸し", title: "棚卸し", to: "/stocktake" },
    {
      id: "ui-11b",
      label: "バックアップ・復元",
      title: "バックアップ・復元",
      to: "/settings/backup",
    },
    { id: "ui-11c", label: "操作ログ", title: "操作ログ", to: "/settings/logs" },
    { id: "ui-11a", label: "在庫少の基準", title: "在庫少の基準", to: "/settings/thresholds" },
    { id: "ui-13", label: "整合性検証", title: "整合性検証", to: "/settings/integrity" },
    { id: "ui-15", label: "取引先管理", title: "取引先管理", to: "/settings/suppliers" },
  ];

  it("UI-12: 25 の入口が同じ id・行き先・名で残る", () => {
    const byId = (a: { id: string }, b: { id: string }) => a.id.localeCompare(b.id);
    const actual = navigation
      .flatMap((area) => area.items)
      .map(({ id, label, title, to, search, activeMatch }) => ({
        id,
        label,
        title,
        to,
        search,
        activeMatch,
      }));
    expect(actual).toHaveLength(25);
    expect(actual.sort(byId)).toEqual(ENTRIES.sort(byId));
  });

  it("UI-12: 3 つの組と順が 52 §52.4 と同じ", () => {
    expect(
      navigation.map((area) => [area.id, area.label, area.items.map((item) => item.label)]),
    ).toEqual([
      [
        "main",
        undefined,
        [
          "ホーム",
          "入庫記録",
          "商品検索・一覧",
          "商品登録",
          "一括価格改定",
          "日次売上",
          "棚卸し",
          "在庫の履歴",
          "取引先管理",
          "バックアップ・復元",
          "在庫少の基準",
        ],
      ],
      [
        "other",
        "ほかの作業",
        [
          "在庫照会",
          "在庫少一覧",
          "月次売上",
          "一括インポート",
          "廃棄・破損",
          "詰め替え・切り分け",
          "入出庫履歴",
          "操作ログ",
          "整合性検証",
        ],
      ],
      [
        "current-register",
        "今のレジの作業",
        ["売上データ取込み", "PLU書出し", "レシートの控え", "返品・交換", "手動販売出庫"],
      ],
    ]);
  });
});

describe("navigation config REQ-902", () => {
  it("marks ui-11c active at /settings/logs", () => {
    const item = navigation.flatMap((area) => area.items).find((entry) => entry.id === "ui-11c");
    expect(item).toMatchObject({ status: "active", to: "/settings/logs" });
  });
});

describe("navigation config REQ-904", () => {
  it("test_navigation_req904_ui13_active_at_settings_integrity", () => {
    // REQ-904: 在庫整合性検証画面への operator 到達導線
    const item = navigation.flatMap((area) => area.items).find((entry) => entry.id === "ui-13");
    expect(item).toMatchObject({ status: "active", to: "/settings/integrity" });
  });
});

describe("navigation config REQ-105 / UI-14", () => {
  it("test_navigation_req105_ui14_active_at_products_price_revision", () => {
    const item = navigation.flatMap((area) => area.items).find((entry) => entry.id === "ui-14");
    expect(item).toMatchObject({
      label: "一括価格改定",
      title: "一括価格改定",
      status: "active",
      to: "/products/price-revision",
    });
  });
});

describe("navigation config REQ-107 / UI-15", () => {
  it("test_navigation_req107_ui15_active_at_settings_suppliers", () => {
    const item = navigation.flatMap((area) => area.items).find((entry) => entry.id === "ui-15");
    expect(item).toMatchObject({
      label: "取引先管理",
      title: "取引先管理",
      status: "active",
      to: "/settings/suppliers",
    });
  });
});

describe("navigation config REQ-210 / UI-16", () => {
  it("test_navigation_req210_ui16_active_at_inventory_transfer_after_disposal", () => {
    // U1 / C-NAV（79 UI-16-D1・§79.7）: 「ほかの作業」の「廃棄・破損」の次に「詰め替え・切り分け」
    const otherArea = navigation.find((area) => area.id === "other");
    const ids = otherArea?.items.map((entry) => entry.id) ?? [];
    expect(ids.indexOf("ui-16")).toBe(ids.indexOf("ui-05") + 1);
    expect(otherArea?.items.find((entry) => entry.id === "ui-16")).toMatchObject({
      label: "詰め替え・切り分け",
      title: "詰め替え・切り分け",
      description: "仕入れた品を別の商品にした数を移します",
      status: "active",
      to: "/inventory/transfer",
    });
  });
});

describe("navigation config sidebar pending links", () => {
  it("test_navigation_req101_ui01b_active_at_products_new", () => {
    // REQ-101: 商品登録画面への operator 到達導線
    const item = navigation
      .flatMap((area) => area.items)
      .find((entry) => entry.id === "ui-01b-new");
    expect(item).toMatchObject({ status: "active", to: "/products/new" });
  });

  it("test_navigation_req302_ui06b_active_deep_link_low_stock", () => {
    // REQ-302: 在庫少一覧は UI-06a の low_stock filter へ deep-link する
    const items = navigation.flatMap((area) => area.items);
    expect(items.find((entry) => entry.id === "ui-06b")).toMatchObject({
      status: "active",
      to: "/stock",
      search: { status: "low_stock" },
      activeMatch: { searchKey: "status", is: "low_stock" },
    });
    expect(items.find((entry) => entry.id === "ui-06a")).toMatchObject({
      activeMatch: { searchKey: "status", isNot: "low_stock" },
    });
  });

  it("test_navigation_all_items_no_pending_status", () => {
    expect(navigation.flatMap((area) => area.items)).not.toContainEqual(
      expect.objectContaining({ status: "pending" }),
    );
  });
});

describe("navigation config REQ-303 / UI-06d", () => {
  it("navigation keeps both 在庫の履歴 and 入出庫履歴", () => {
    const placeOf = (id: string) =>
      navigation.flatMap((area) =>
        area.items
          .filter((item) => item.id === id)
          .map(({ label, title, to, status }) => ({ area: area.id, label, title, to, status })),
      );
    expect(placeOf("ui-06d")).toEqual([
      {
        area: "main",
        label: "在庫の履歴",
        title: "在庫の履歴",
        to: "/inventory/history",
        status: "active",
      },
    ]);
    expect(placeOf("ui-02b-05b")).toEqual([
      {
        area: "other",
        label: "入出庫履歴",
        title: "入出庫履歴",
        to: "/inventory/records",
        status: "active",
      },
    ]);
  });
});

describe("navigation config REQ-908 / UI-09c", () => {
  it("test_navigation_req908_ui09c_active_at_reports_receipts_after_ui08", () => {
    // U2（SCREEN_DESIGN UI-09c-D1・52 §52.3）: 「今のレジの作業」の PLU書出しの次に「レシートの控え」
    const registerArea = navigation.find((area) => area.id === "current-register");
    const ids = registerArea?.items.map((entry) => entry.id) ?? [];
    expect(ids.indexOf("ui-09c")).toBe(ids.indexOf("ui-08") + 1);
    expect(registerArea?.items.find((entry) => entry.id === "ui-09c")).toMatchObject({
      label: "レシートの控え",
      title: "レシートの控え",
      status: "active",
      to: "/reports/receipts",
    });
  });
});
