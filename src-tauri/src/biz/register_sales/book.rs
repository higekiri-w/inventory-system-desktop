//! 受け払いの額（SPEC-REG-D4）、売れた日の幅（D5）、集計する日と期間の和（D6）
//!
//! 集計する日を決めるのは `book` だけ。店主の答えが違えば、ここと試験だけを直す。

use super::handed_over_line;
use super::stock::DaySpan;
use crate::biz::unit_amount::{stock_unit_kind, StockUnitKind};
use crate::biz::BizError;
use crate::db::register_sales_repo::{self as repo, LineRow, PaymentRow, SaleRow};
use crate::db::{product_repo, DbConnection, DbError};
use crate::io::register_document::{Direction, LineBody, MoneyState, PaymentBody, PaymentMethod};
use chrono::{Days, NaiveDate};
use std::collections::BTreeMap;

/// オフラインの会計が送られるまでの上限の日数（SPEC-REG-D5。公式の文書の最長 72 時間）
const OFFLINE_DAYS: Days = Days::new(3);

fn too_large() -> BizError {
    BizError::ValidationFailed("会計の額か数の合計が大きすぎます".to_string())
}

fn add(total: &mut i64, value: i64) -> Result<(), BizError> {
    *total = total.checked_add(value).ok_or_else(too_large)?;
    Ok(())
}

// ---- 受け払いの額（SPEC-REG-D4）

pub(super) fn payment_row(
    kind: &str,
    external_id: &str,
    sale_id: Option<&str>,
    paid_on: NaiveDate,
    method: Option<&PaymentMethod>,
    amount_yen: i64,
) -> PaymentRow {
    let (method, method_name) = match method {
        None => (None, None),
        Some(PaymentMethod::Cash) => (Some("cash"), None),
        Some(PaymentMethod::Card) => (Some("card"), None),
        Some(PaymentMethod::Voucher) => (Some("voucher"), None),
        Some(PaymentMethod::Other(name)) => (Some("other"), Some(name.clone())),
    };
    PaymentRow {
        kind: kind.to_string(),
        external_id: external_id.to_string(),
        sale_id: sale_id.map(str::to_string),
        paid_on,
        method: method.map(str::to_string),
        method_name,
        amount_yen,
    }
}

fn payment_method(row: &PaymentRow) -> Option<PaymentMethod> {
    match (row.method.as_deref(), &row.method_name) {
        (Some("cash"), _) => Some(PaymentMethod::Cash),
        (Some("card"), _) => Some(PaymentMethod::Card),
        (Some("voucher"), _) => Some(PaymentMethod::Voucher),
        (_, Some(name)) => Some(PaymentMethod::Other(name.clone())),
        _ => None,
    }
}

/// 完了した会計の、まだ届いていない受取。行の和（戻りは負）から、成立した支払いを引いた残り。無ければ 0
pub(super) fn unlisted_yen(lines: &[LineBody], payments: &[PaymentBody]) -> Result<i64, BizError> {
    let lines = lines.iter().map(|line| match line.direction {
        Direction::HandedOver => i128::from(line.amount_yen),
        Direction::Returned => -i128::from(line.amount_yen),
    });
    let payments = payments
        .iter()
        .filter(|payment| payment.state == MoneyState::Settled)
        .map(|payment| i128::from(payment.amount_yen));
    let unlisted = lines.sum::<i128>() - payments.sum::<i128>();
    i64::try_from(unlisted.max(0)).map_err(|_| too_large())
}

// ---- 売れた日の幅と、会計の日（SPEC-REG-D5・D6 の 1・2）

pub(super) struct SaleDays {
    sale: SaleRow,
    /// 店の日の答え
    answered_on: Option<NaiveDate>,
}

impl SaleDays {
    pub(super) fn span(&self) -> DaySpan {
        let to = self.answered_on.unwrap_or(self.sale.completed_on);
        let from = if self.answered_on.is_some() {
            Some(to)
        } else if self.sale.late_entry {
            None
        } else if self.sale.day_tentative {
            // 端末の時計は、幅を広げるときにだけ使う（X31）
            let sent_from = to - OFFLINE_DAYS;
            Some(
                self.sale
                    .device_on
                    .map_or(sent_from, |day| day.min(sent_from)),
            )
        } else {
            Some(to)
        };
        DaySpan { from, to }
    }

    /// 会計を集計する日。店の答え、端末の日、記録した日の順。記録した日より後の端末の日は使わない
    fn day(&self) -> NaiveDate {
        let recorded_on = self.sale.completed_on;
        let device_on = self.sale.device_on.filter(|day| *day <= recorded_on);
        self.answered_on.or(device_on).unwrap_or(recorded_on)
    }

    /// 記録した日のお金は、会計の日と一緒に動く。別の日の返金は動かない
    fn money_day(&self, paid_on: NaiveDate) -> NaiveDate {
        if paid_on == self.sale.completed_on {
            self.day()
        } else {
            paid_on
        }
    }

    /// 売れた日が仮（オフラインの支払いがある、まだ届いていない受取がある、紙から打った）で、店もまだ答えていない
    fn is_tentative(&self) -> bool {
        (self.sale.day_tentative || self.sale.late_entry) && self.answered_on.is_none()
    }
}

/// 会計の番号と、日を決める材料
pub(super) fn sale_days(conn: &DbConnection, sale_id: &str) -> Result<(i64, SaleDays), BizError> {
    let (no, sale) = repo::find_sale(conn, sale_id)?.ok_or(DbError::NotFound)?;
    let answered_on = repo::find_day_answer(conn, sale_id)?;
    Ok((no, SaleDays { sale, answered_on }))
}

// ---- 会計の割当て（SPEC-REG-D6 の 3〜5）

struct BookedSale {
    days: SaleDays,
    money: Vec<PaymentRow>,
    /// 行の番号の順
    lines: Vec<LineRow>,
}

enum Booked<'a> {
    Money(&'a PaymentRow),
    Line(&'a LineRow),
}

struct Entry<'a> {
    day: NaiveDate,
    booked: Booked<'a>,
    /// 受取と渡した行は正、返金と戻った行は負
    amount_yen: i64,
    /// 行の最初の割当。数量・割引・直せない行は、ここで 1 回だけ数える
    first: bool,
}

/// 会計 1 件の受け払いと行を、集計する日に割り当てる。期間で切る前の全部を返す
fn book(sale: &BookedSale) -> Vec<Entry<'_>> {
    let mut entries: Vec<Entry> = sale
        .money
        .iter()
        .map(|payment| Entry {
            day: sale.days.money_day(payment.paid_on),
            booked: Booked::Money(payment),
            amount_yen: payment.amount_yen,
            first: true,
        })
        .collect();
    let line_entry = |line, day, amount_yen, first| Entry {
        day,
        booked: Booked::Line(line),
        amount_yen,
        first,
    };
    if sale.lines.iter().any(|line| !line.returned) {
        entries.extend(sale.lines.iter().map(|line| {
            let sign = if line.returned { -1 } else { 1 };
            line_entry(line, sale.days.day(), sign * line.amount_yen, true)
        }));
        return entries;
    }
    // 戻った行だけの会計は、返金が成立した額だけを、返金の日に引く。店の日の答えで動いた後の、日と番号の順
    let mut refunds: Vec<_> = sale
        .money
        .iter()
        .filter(|payment| payment.amount_yen < 0)
        .map(|refund| {
            let day = sale.days.money_day(refund.paid_on);
            (day, &refund.external_id, -refund.amount_yen)
        })
        .collect();
    refunds.sort();
    for line in &sale.lines {
        if line.amount_yen == 0 {
            entries.push(line_entry(line, sale.days.day(), 0, true));
        }
        let (mut due, mut first) = (line.amount_yen, true);
        for (day, _, left) in &mut refunds {
            let taken = due.min(*left);
            if taken > 0 {
                entries.push(line_entry(line, *day, -taken, first));
                due -= taken;
                *left -= taken;
                first = false;
            }
        }
    }
    entries
}

// ---- 期間の和

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SalesTotals {
    /// 受取 − 成立した返金
    pub total_yen: i64,
    pub methods: Vec<MethodTotal>,
    /// 品（`None` は決まらない）ごと
    pub products: Vec<GroupTotal<String>>,
    /// 部門（`None` は決まらない）ごと
    pub departments: Vec<GroupTotal<i64>>,
    /// 行の割引の和。戻った行は引く
    pub discount_yen: i64,
    /// `total_yen` − 商品別の和。返金待ちなどの差
    pub gap_yen: i64,
    /// この期間に入れた会計のうち、売れた日が仮のものの件数
    pub tentative_sales: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MethodTotal {
    /// `None` は不明
    pub method: Option<PaymentMethod>,
    pub received_yen: i64,
    /// 返した額。0 以上
    pub refunded_yen: i64,
}

/// 個数と長さを足さない（SPEC-UNIT-D3）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroupTotal<K> {
    pub key: Option<K>,
    pub amount_yen: i64,
    pub count_points: i64,
    pub length_cm: i64,
    /// 未決のまま、数量を個か cm に直せない行の数
    pub unmeasured_lines: i64,
}

impl<K> GroupTotal<K> {
    fn new(key: Option<K>) -> Self {
        Self {
            key,
            amount_yen: 0,
            count_points: 0,
            length_cm: 0,
            unmeasured_lines: 0,
        }
    }

    fn add(&mut self, other: &GroupTotal<()>) -> Result<(), BizError> {
        add(&mut self.amount_yen, other.amount_yen)?;
        add(&mut self.count_points, other.count_points)?;
        add(&mut self.length_cm, other.length_cm)?;
        add(&mut self.unmeasured_lines, other.unmeasured_lines)
    }
}

/// 日計は同じ日を 2 つ、月計は初日と末日を渡す（両端を含む）
pub(crate) fn sales_between(
    conn: &DbConnection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<SalesTotals, BizError> {
    let within = |day: NaiveDate| from <= day && day <= to;
    let mut tally = Tally::default();
    for sale_id in repo::list_sales_touching(conn, from, to)? {
        let sale = BookedSale {
            days: sale_days(conn, &sale_id)?.1,
            money: repo::list_payments(conn, &sale_id)?,
            lines: repo::list_lines(conn, &sale_id)?,
        };
        if sale.days.is_tentative() && within(sale.days.day()) {
            tally.tentative_sales += 1;
        }
        for entry in book(&sale) {
            if within(entry.day) {
                match entry.booked {
                    Booked::Money(payment) => tally.money(payment)?,
                    Booked::Line(line) => tally.line(conn, line, &entry)?,
                }
            }
        }
    }
    // 完了した会計が無い受け払いは、直に入れる
    for payment in repo::list_payments_without_sale(conn, from, to)? {
        tally.money(&payment)?;
    }
    tally.totals()
}

#[derive(Default)]
struct Tally {
    methods: BTreeMap<Option<PaymentMethod>, (i64, i64)>,
    products: BTreeMap<Option<String>, GroupTotal<String>>,
    departments: BTreeMap<Option<i64>, GroupTotal<i64>>,
    discount_yen: i64,
    tentative_sales: i64,
}

impl Tally {
    fn money(&mut self, payment: &PaymentRow) -> Result<(), BizError> {
        let (received, refunded) = self.methods.entry(payment_method(payment)).or_default();
        if payment.amount_yen > 0 {
            add(received, payment.amount_yen)
        } else {
            add(refunded, -payment.amount_yen)
        }
    }

    fn line(
        &mut self,
        conn: &DbConnection,
        line: &LineRow,
        entry: &Entry<'_>,
    ) -> Result<(), BizError> {
        let mut group = GroupTotal::new(None);
        group.amount_yen = entry.amount_yen;
        if entry.first {
            let sign = if line.returned { -1 } else { 1 };
            add(&mut self.discount_yen, sign * line.discount_yen)?;
            match (&line.product_code, line.stock_quantity) {
                (Some(product), Some(quantity)) => {
                    let product = product_repo::find_by_product_code(conn, product)?
                        .ok_or(DbError::NotFound)?
                        .product;
                    match stock_unit_kind(product.stock_unit) {
                        StockUnitKind::Count => group.count_points = sign * quantity,
                        StockUnitKind::Length => group.length_cm = sign * quantity,
                    }
                }
                _ if line.outcome == "ask" => group.unmeasured_lines = 1,
                _ => {}
            }
        }
        let product = line.product_code.clone();
        let department = department(conn, line)?;
        self.products
            .entry(product.clone())
            .or_insert_with(|| GroupTotal::new(product))
            .add(&group)?;
        self.departments
            .entry(department)
            .or_insert_with(|| GroupTotal::new(department))
            .add(&group)
    }

    fn totals(self) -> Result<SalesTotals, BizError> {
        let mut total_yen = 0;
        let mut methods = Vec::new();
        for (method, (received_yen, refunded_yen)) in self.methods {
            add(&mut total_yen, received_yen)?;
            add(&mut total_yen, -refunded_yen)?;
            methods.push(MethodTotal {
                method,
                received_yen,
                refunded_yen,
            });
        }
        let mut gap_yen = total_yen;
        for product in self.products.values() {
            gap_yen = gap_yen
                .checked_sub(product.amount_yen)
                .ok_or_else(too_large)?;
        }
        Ok(SalesTotals {
            total_yen,
            methods,
            products: self.products.into_values().collect(),
            departments: self.departments.into_values().collect(),
            discount_yen: self.discount_yen,
            gap_yen,
            tentative_sales: self.tentative_sales,
        })
    }
}

/// 集計に使う部門（SPEC-REG-D3）。戻った行の品が元の行と同じ間だけは、元の行の部門
fn department(conn: &DbConnection, line: &LineRow) -> Result<Option<i64>, BizError> {
    let original = match (&line.original_sale_id, &line.original_line_id) {
        (Some(sale_id), Some(line_id)) => handed_over_line(conn, sale_id, line_id)?
            .filter(|original| original.product_code == line.product_code),
        _ => None,
    };
    Ok(original.as_ref().unwrap_or(line).department_id)
}
