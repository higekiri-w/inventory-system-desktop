//! REQ-903 / D-191: 以前の再送記録と単品登録は NULL のままにする。
pub(crate) const UNCONFIRMED_PRODUCT_BATCH: &str = "
ALTER TABLE product_create_requests
    ADD COLUMN batch_unconfirmed INTEGER CHECK (batch_unconfirmed = 1);
CREATE UNIQUE INDEX idx_product_create_requests_unconfirmed
    ON product_create_requests(batch_unconfirmed) WHERE batch_unconfirmed = 1;
";
