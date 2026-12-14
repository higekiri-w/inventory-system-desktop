export const NO_PRODUCT_MATCH = { kind: "no-match", text: "該当する商品がありません" } as const;

export type ProductSearchNotice = typeof NO_PRODUCT_MATCH | { kind: "message"; text: string };
