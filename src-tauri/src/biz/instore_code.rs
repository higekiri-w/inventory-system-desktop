//! 店内コードの発番と番号の重なりの検査（30 §4.3、D-214）
//!
//! 形は `24`＋発番時の部門 2 桁＋通し番号 8 桁＋EAN-13 の検査数字。部門の桁は見た目だけで、読み返さない（TD-1163）。

use crate::db::instore_code_repo;
use crate::db::{product_repo, register_items_repo, DbConnection};

use super::{jan_code, BizError};

/// 販売番号として有効か（全桁 0 を除く ASCII 数字 8/13 桁で検査数字が合う。30 §4.3）
pub(crate) fn is_valid_sales_number(number: &str) -> bool {
    jan_code::validate(number).is_ok() && number.bytes().any(|digit| digit != b'0')
}

fn compose(department_id: i64, serial: i64) -> String {
    let body = format!("24{department_id:02}{serial:08}");
    let check = jan_code::ean13_check_digit(&body);
    format!("{body}{check}")
}

/// 新しい店内コードを 1 つ出す。商品が使っている番号と、前に読んだレジの商品の番号は飛ばす。
/// 通し番号は戻さないので、使わなくなった番号も別の商品に付かない（TD-108）
pub(crate) fn issue(conn: &DbConnection, department_id: i64) -> Result<String, BizError> {
    if !(1..=99).contains(&department_id) {
        return Err(BizError::ValidationFailed(
            "この部門には店内コードを付けられません".to_string(),
        ));
    }
    loop {
        let serial = instore_code_repo::take_serial(conn)?.ok_or_else(|| {
            BizError::ValidationFailed(
                "店内コードの番号を使い切りました。開発の担当へ連絡してください".to_string(),
            )
        })?;
        let code = compose(department_id, serial);
        if !product_repo::is_number_used(conn, &code)?
            && !register_items_repo::is_number_seen(conn, &code)?
        {
            return Ok(code);
        }
    }
}

/// JAN として入れる番号が、店内コードとして出した番号でないことを確かめる。今の商品が持たない番号
/// （復元で消えた商品のラベルなど）も断る（TD-108）
pub(crate) fn check_jan_is_free(conn: &DbConnection, jan: &str) -> Result<(), BizError> {
    let next = instore_code_repo::next_serial(conn)?;
    let message = match product_repo::find_by_instore_code(conn, jan)? {
        Some(holder) => format!(
            "この番号は「{}」の店内コードです。バーコードを読み違えていないか確かめてください",
            holder.name
        ),
        None if instore_code_repo::serial_of(jan).is_some_and(|serial| serial < next) =>
        {
            "この番号は店内コードに使う番号なので、JAN にできません。番号なしで登録し、ラベルを貼ってください。復元で消えた商品は、一覧から番号なしで入れ直せます".to_string()
        }
        None => return Ok(()),
    };
    Err(BizError::ValidationFailedAt {
        field: "jan_code".to_string(),
        message,
    })
}

#[cfg(test)]
mod tests;
