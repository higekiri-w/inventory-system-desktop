use super::*;
use crate::biz::product_service::tests::{read_register, register_item};
use crate::biz::register_items;
use crate::db::register_items_repo::is_number_seen;
use crate::db::test_support::{seed_product, setup_test_db};
use crate::io::register_item::RegisterItem;

/// 検査数字まで手で計算した 13 桁（`24`＋部門＋通し番号 8 桁）。部門は 1〜99
#[test]
fn test_instore_code_req101_is_24_department_serial_and_check_digit() {
    let (_dir, conn) = setup_test_db();
    assert_eq!(issue(&conn, 1).unwrap(), "2401000000010");
    assert_eq!(issue(&conn, 21).unwrap(), "2421000000025");
    assert_eq!(issue(&conn, 99).unwrap(), "2499000000031");
    for outside in [0, 100] {
        assert!(matches!(
            issue(&conn, outside),
            Err(BizError::ValidationFailed(message))
                if message == "この部門には店内コードを付けられません"
        ));
    }
    assert_eq!(instore_code_repo::next_serial(&conn).unwrap(), 4);
}

/// 外から来た頭 24 の番号（TD-884）は飛ばす。通し番号は戻さない
#[test]
fn test_instore_code_req101_skips_numbers_products_already_use() {
    let (_dir, conn) = setup_test_db();
    seed_product(&conn, "OUTSIDE");
    conn.execute(
        "UPDATE products SET jan_code = '2401000000010' WHERE product_code = 'OUTSIDE'",
        [],
    )
    .unwrap();
    assert_eq!(issue(&conn, 1).unwrap(), compose(1, 2));
    // 番号を持つ商品が無くなっても、出した番号には戻らない（TD-108）
    assert_eq!(issue(&conn, 1).unwrap(), compose(1, 3));
}

/// 前に読んだレジの品が SKU か JAN に持つ番号は飛ばす。頭 24 や通し番号だけが同じ番号は飛ばさない
#[test]
fn test_instore_code_req101_skips_numbers_the_register_has() {
    let (_dir, mut conn) = setup_test_db();
    seed_product(&conn, "LINKED");
    let [linked, jan_only, register_only, gone, other_department] = [
        compose(1, 1),
        compose(1, 2),
        compose(1, 3),
        compose(1, 4),
        compose(2, 6),
    ];
    let items = vec![
        RegisterItem {
            mark: Some("LINKED".to_string()),
            ..register_item("V1", None, Some(&linked))
        },
        // SKU は、付く番号 5 と終わりの検査数字だけが違う
        register_item("V2", Some(&jan_only), Some("2401000000059")),
        register_item("V3", None, Some(&register_only)),
        register_item("V4", None, Some(&gone)),
        register_item("V6", None, Some(&other_department)),
    ];
    read_register(&mut conn, items);
    register_items::set_register_only(&mut conn, "V3").unwrap();
    let removed = RegisterItem {
        values: None,
        ..register_item("V4", None, None)
    };
    read_register(&mut conn, vec![removed]);
    let links = register_items::links(&conn).unwrap();
    assert_eq!(links.get("V1").map(String::as_str), Some("LINKED"));

    // 先に直に見る。`issue` からだと、比べ方の誤りで番号を使い切るまで回る
    assert!(!is_number_seen(&conn, &compose(1, 6)).unwrap());
    assert_eq!(issue(&conn, 1).unwrap(), compose(1, 5));
    assert_eq!(issue(&conn, 1).unwrap(), compose(1, 6));
}

#[test]
fn test_instore_code_req101_stops_after_the_last_serial() {
    let (_dir, conn) = setup_test_db();
    conn.execute("UPDATE instore_code_sequence SET next_no = 99999999", [])
        .unwrap();
    assert_eq!(issue(&conn, 1).unwrap(), compose(1, 99_999_999));
    assert!(matches!(
        issue(&conn, 1),
        Err(BizError::ValidationFailed(message)) if message.contains("使い切りました")
    ));
}

#[test]
fn test_instore_code_req101_sales_number_rejects_all_zero_and_bad_check_digit() {
    for valid in ["2401000000010", "49123456"] {
        assert!(is_valid_sales_number(valid), "{valid}");
    }
    for invalid in ["0000000000000", "00000000", "49123457", ""] {
        assert!(!is_valid_sales_number(invalid), "{invalid}");
    }
}
