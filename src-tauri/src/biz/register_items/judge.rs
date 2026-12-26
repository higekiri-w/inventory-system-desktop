//! 1 商品の違いの判断（37 の SPEC-RITEM-D2）。DB を読まない

use crate::io::register_item::ItemValues;
use serde_json::{json, Map, Value};

/// 前に両方が同じだった値。無い項目は、一致した値が無い。`null` は「空で一致した」
pub(super) type Base = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Name,
    Price,
    Tax,
    Jan,
    Sku,
}

impl Field {
    /// `Sku` は、`Jan` を店が選ぶかを見てから決めるので、後に置く
    pub const ALL: [Self; 5] = [Self::Name, Self::Price, Self::Tax, Self::Jan, Self::Sku];

    /// `base` の key。`ItemValues` の JSON と同じ名前
    pub fn key(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Price => "price_yen",
            Self::Tax => "tax_rate",
            Self::Jan => "jan",
            Self::Sku => "sku",
        }
    }

    pub fn of(self, values: &ItemValues) -> Value {
        match self {
            Self::Name => json!(values.name),
            Self::Price => json!(values.price_yen),
            Self::Tax => json!(values.tax_rate),
            Self::Jan => json!(values.jan),
            Self::Sku => json!(values.sku),
        }
    }

    pub fn same(self, a: &ItemValues, b: &ItemValues) -> bool {
        match self {
            Self::Name => a.name == b.name,
            Self::Price => a.price_yen == b.price_yen,
            Self::Tax => a.tax_rate == b.tax_rate,
            Self::Jan => a.jan == b.jan,
            Self::Sku => a.sku == b.sku,
        }
    }

    /// 比べる項目か。レジでほかの色とまとまっている間は、名前と税を比べない
    pub fn compared(self, seen: &ItemValues) -> bool {
        !(seen.shared && matches!(self, Self::Name | Self::Tax))
    }

    fn copy(self, from: &ItemValues, to: &mut ItemValues) {
        match self {
            Self::Name => to.name.clone_from(&from.name),
            Self::Price => to.price_yen = from.price_yen,
            Self::Tax => to.tax_rate.clone_from(&from.tax_rate),
            Self::Jan => to.jan.clone_from(&from.jan),
            Self::Sku => to.sku.clone_from(&from.sku),
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct Verdict {
    /// 送る値の全部。送る項目が無ければ None
    pub body: Option<ItemValues>,
    /// 店が選ぶ項目
    pub ask: Vec<Field>,
    /// 0 円なので売価を送らない
    pub zero: bool,
}

/// `app` は店の商品、`seen` はレジで最後に見た値
pub(super) fn judge(app: &ItemValues, seen: &ItemValues, base: &Base) -> Verdict {
    let (mut body, mut ask, mut zero) = (seen.clone(), Vec::new(), false);
    for field in Field::ALL {
        if field.same(app, seen) || !field.compared(seen) {
            continue;
        }
        if field == Field::Sku {
            if !ask.contains(&Field::Jan) {
                field.copy(app, &mut body);
            }
        } else if base.get(field.key()) != Some(&field.of(seen)) {
            ask.push(field);
        } else if field == Field::Price && app.price_yen == Some(0) {
            zero = true;
        } else {
            field.copy(app, &mut body);
        }
    }
    Verdict {
        body: (body != *seen).then_some(body),
        ask,
        zero,
    }
}
