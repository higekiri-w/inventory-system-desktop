use super::*;
use crate::db::test_support::{seed_product, setup_test_db};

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
