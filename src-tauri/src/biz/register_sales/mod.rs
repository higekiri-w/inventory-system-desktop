//! 会計の芯（34、SPEC-REG-D1〜D7。D-194 の L4a）
//!
//! レジで完了した会計を保存し、行ごとの結論と、日と月の和を求める。
//! 通信（`register_sales_sync`）・店が答える画面（L5）・在庫への反映（L6）は、この module の関数を使う側が持つ。

mod book;
mod outcome;
mod stock;
#[cfg(test)]
mod tests;

use crate::biz::unit_amount::stock_unit_kind;
use crate::biz::BizError;
use crate::constants::MAX_LINE_QUANTITY;
use crate::db::product_repo::{self, Product};
use crate::db::register_sales_repo::{self as repo, DocumentRow, LineRow, SaleRow};
use crate::db::{system_repo, DbConnection, DbError};
use crate::io::register_document::{
    Direction, DocumentBody, MoneyState, OriginalLine, PaymentMethod, RegisterDocument, SaleBody,
    SaleState,
};
use chrono::{DateTime, FixedOffset, NaiveDate, SecondsFormat, Utc};
use outcome::{Item, Moves, Outcome, SoldLine, Source};
use rusqlite::Transaction;
use std::collections::{BTreeSet, HashMap};
pub(crate) use stock::DaySpan;
use stock::LineKey;

/// レジ側の商品の番号 → `product_code`。L3 の表ができるまで引数で受ける
pub(crate) type ItemLinks = HashMap<String, String>;

/// 文に、応答の中身や番号を入れない
fn refused(what: &str) -> BizError {
    BizError::ValidationFailed(format!("レジの会計を保存できません。{what}"))
}

/// 保存した JSON を読めない。中身を文に入れない
fn unreadable() -> BizError {
    DbError::QueryFailed("保存したレジの会計の記録を読めません".to_string()).into()
}

fn parse_saved<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, BizError> {
    serde_json::from_str(json).map_err(|_| unreadable())
}

/// 日本の日付
fn jst_day(instant: &str) -> Result<NaiveDate, BizError> {
    let jst = FixedOffset::east_opt(9 * 60 * 60).ok_or_else(unreadable)?;
    let instant = DateTime::parse_from_rfc3339(instant).map_err(|_| unreadable())?;
    Ok(instant.with_timezone(&jst).date_naive())
}

fn begin(conn: &mut DbConnection) -> Result<Transaction<'_>, BizError> {
    Ok(conn.transaction().map_err(DbError::from)?)
}

fn commit(tx: Transaction<'_>) -> Result<(), BizError> {
    Ok(tx.commit().map_err(DbError::from)?)
}

// ---- 読取り

/// 読取りを最後まで終えたこと。`mark` の中身は adapter だけが読む
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReadEnd {
    pub mark: String,
    pub unreadable: Vec<DaySpan>,
    /// 最後に成功した読取りを始めた時の、PC の時刻。芯は比べない
    pub read_at: String,
}

/// 最後まで読み終えた 1 回の読取りを、全部か無しで保存し、求め直して、印を進める
pub(crate) fn receive(
    conn: &mut DbConnection,
    docs: Vec<RegisterDocument>,
    end: &ReadEnd,
    links: &ItemLinks,
) -> Result<(), BizError> {
    let docs = docs
        .into_iter()
        .map(checked)
        .collect::<Result<Vec<_>, _>>()?;
    let tx = begin(conn)?;
    let mut changed = BTreeSet::new();
    for doc in docs {
        changed.extend(keep(&tx, doc)?);
    }
    settle(&tx, &changed, links)?;
    let json = serde_json::json!([end.mark, stock::spans_to_json(&end.unreadable), end.read_at]);
    system_repo::upsert_setting(&tx, repo::LAST_READ_KEY, &json.to_string())?;
    commit(tx)
}

pub(crate) fn last_read(conn: &DbConnection) -> Result<Option<ReadEnd>, BizError> {
    let Some(json) = system_repo::get_setting(conn, repo::LAST_READ_KEY)? else {
        return Ok(None);
    };
    let (mark, unreadable, read_at) = parse_saved(&json)?;
    Ok(Some(ReadEnd {
        mark,
        unreadable: stock::spans_from_json(unreadable)?,
        read_at,
    }))
}

/// 形を検査し、日時を UTC の決まった書き方にそろえる
fn checked(mut doc: RegisterDocument) -> Result<RegisterDocument, BizError> {
    let filled = |id: &str| match id {
        "" => Err(refused("番号が空です")),
        _ => Ok(()),
    };
    let not_negative = |yen: i64| match yen {
        0.. => Ok(()),
        _ => Err(refused("額が負です")),
    };
    let utc = |instant: &mut String| -> Result<(), BizError> {
        let parsed =
            DateTime::parse_from_rfc3339(instant).map_err(|_| refused("日時が読めません"))?;
        *instant = parsed
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Nanos, true);
        Ok(())
    };
    filled(&doc.external_id)?;
    utc(&mut doc.updated_at)?;
    match &mut doc.body {
        DocumentBody::Sale(sale) => {
            if let Some(completed_at) = &mut sale.completed_at {
                utc(completed_at)?;
            } else if sale.state == SaleState::Completed {
                return Err(refused("完了の日時がありません"));
            }
            let mut line_ids = BTreeSet::new();
            for line in &sale.lines {
                filled(&line.line_id)?;
                if !line_ids.insert(&line.line_id) {
                    return Err(refused("行の番号が重なっています"));
                }
                line.item_id.as_deref().map_or(Ok(()), filled)?;
                not_negative(line.amount_yen)?;
                not_negative(line.discount_yen)?;
                if let Some(original) = &line.original {
                    if line.direction == Direction::HandedOver {
                        return Err(refused("渡した行に元の行があります"));
                    }
                    filled(&original.sale_id)?;
                    original.line_id.as_deref().map_or(Ok(()), filled)?;
                }
            }
        }
        DocumentBody::Payment(payment) => {
            payment.sale_id.as_deref().map_or(Ok(()), filled)?;
            not_negative(payment.amount_yen)?;
            utc(&mut payment.created_at)?;
            payment.device_at.as_mut().map_or(Ok(()), utc)?;
        }
        DocumentBody::Refund(refund) => {
            refund.sale_id.as_deref().map_or(Ok(()), filled)?;
            not_negative(refund.amount_yen)?;
            utc(&mut refund.created_at)?;
        }
    }
    Ok(doc)
}

// ---- 保存と、新旧の決め方（SPEC-REG-D1）

/// 新旧。完了・成立した内容か、版、更新日時の順に比べる。版の無い内容は、版のある内容より古い
fn age<'a>(
    body: &DocumentBody,
    version: Option<i64>,
    updated_at: &'a str,
) -> (bool, Option<i64>, &'a str) {
    let settled = match body {
        DocumentBody::Sale(sale) => sale.state == SaleState::Completed,
        DocumentBody::Payment(payment) => payment.state == MoneyState::Settled,
        DocumentBody::Refund(refund) => refund.state == MoneyState::Settled,
    };
    (settled, version, updated_at)
}

/// 前より古くない 1 件を保存し、写しを求め直す会計を返す
fn keep(tx: &Transaction<'_>, doc: RegisterDocument) -> Result<Vec<String>, BizError> {
    let (kind, sale_id) = match &doc.body {
        DocumentBody::Sale(_) => ("sale", None),
        DocumentBody::Payment(payment) => ("payment", payment.sale_id.clone()),
        DocumentBody::Refund(refund) => ("refund", refund.sale_id.clone()),
    };
    let saved = repo::find_document(tx, kind, &doc.external_id)?;
    if let Some(saved) = &saved {
        let body = parse_saved(&saved.body)?;
        if age(&doc.body, doc.version, &doc.updated_at)
            < age(&body, saved.version, &saved.updated_at)
        {
            return Ok(Vec::new());
        }
    }
    let row = DocumentRow {
        kind: kind.to_string(),
        external_id: doc.external_id,
        sale_id: sale_id.clone(),
        version: doc.version,
        updated_at: doc.updated_at,
        body: serde_json::to_string(&doc.body).map_err(|_| unreadable())?,
    };
    repo::save_document(tx, &row)?;
    if saved.as_ref().is_some_and(|saved| saved.body == row.body) {
        return Ok(Vec::new());
    }
    match &doc.body {
        DocumentBody::Sale(_) => Ok(vec![row.external_id]),
        DocumentBody::Payment(payment) => {
            let (method, yen) = (payment.method.as_ref(), payment.amount_yen);
            save_money(tx, &row, payment.state, &payment.created_at, method, yen)?;
            // まだ届いていない受取と、オフラインかどうかが変わる。前に指していた会計と、今指す会計
            let before = saved.and_then(|saved| saved.sale_id);
            Ok(before.into_iter().chain(sale_id).collect())
        }
        DocumentBody::Refund(refund) => {
            let (method, yen) = (refund.method.as_ref(), -refund.amount_yen);
            save_money(tx, &row, refund.state, &refund.created_at, method, yen)?;
            Ok(Vec::new())
        }
    }
}

/// 支払いか返金の、自分の番号の 1 行を置き換える。成立していなければ行は無い
fn save_money(
    tx: &Transaction<'_>,
    document: &DocumentRow,
    state: MoneyState,
    created_at: &str,
    method: Option<&PaymentMethod>,
    amount_yen: i64,
) -> Result<(), BizError> {
    let (kind, id) = (&document.kind, &document.external_id);
    repo::delete_payment(tx, kind, id)?;
    if state == MoneyState::Settled && amount_yen != 0 {
        let (sale_id, day) = (document.sale_id.as_deref(), jst_day(created_at)?);
        let row = book::payment_row(kind, id, sale_id, day, method, amount_yen);
        repo::insert_payment(tx, &row)?;
    }
    Ok(())
}

// ---- 店の答え（SPEC-REG-D7）

/// 行への答え。動いた品と数の 0〜2 件。渡した行は負、戻った行は正、2 件なら違う品で片方ずつ
pub(crate) fn answer_line(
    conn: &mut DbConnection,
    line: &LineKey,
    moves: &[(String, i64)],
    links: &ItemLinks,
) -> Result<i64, BizError> {
    let tx = begin(conn)?;
    let row = repo::find_line(&tx, &line.sale, &line.line)?
        .ok_or_else(|| BizError::NotFound("会計の行".to_string()))?;
    let fits = match moves {
        [] => true,
        [(_, delta)] => (*delta > 0) == row.returned,
        [(a, x), (b, y)] => a != b && (*x > 0) != (*y > 0),
        _ => false,
    };
    let in_range =
        |delta: i64| (1..=MAX_LINE_QUANTITY.unsigned_abs()).contains(&delta.unsigned_abs());
    if !fits || !moves.iter().all(|(_, delta)| in_range(*delta)) {
        return Err(refused("動いた品と数の組が正しくありません"));
    }
    let original = match (&row.original_sale_id, &row.original_line_id) {
        (Some(sale), Some(line)) => handed_over_line(&tx, sale, line)?,
        _ => None,
    };
    for (product, delta) in moves {
        if find_product(&tx, product)?.is_none() {
            return Err(refused("登録の無い商品です"));
        }
        let sold = original
            .as_ref()
            .filter(|original| original.product_code.as_ref() == Some(product))
            .and_then(|original| original.stock_quantity);
        if sold.is_some_and(|sold| *delta > sold) {
            return Err(refused("戻った数が、元の行で売った数より多いです"));
        }
    }
    let json = serde_json::json!(moves).to_string();
    let answer = repo::insert_line_answer(&tx, &line.sale, &line.line, &json)?;
    settle(&tx, &BTreeSet::from([line.sale.clone()]), links)?;
    commit(tx)?;
    Ok(answer)
}

/// 会計への、実際に売れた日の答え。写しに入らず、使うときに読む
pub(crate) fn answer_day(
    conn: &mut DbConnection,
    sale: &str,
    day: NaiveDate,
) -> Result<i64, BizError> {
    let tx = begin(conn)?;
    let (_, row) =
        repo::find_sale(&tx, sale)?.ok_or_else(|| BizError::NotFound("会計".to_string()))?;
    if day > row.completed_on {
        return Err(refused("売れた日が、レジに記録した日より後です"));
    }
    let answer = repo::insert_day_answer(&tx, sale, day)?;
    commit(tx)?;
    Ok(answer)
}

/// 答えを取り消す。前の答えがあれば、それに戻る
pub(crate) fn withdraw_answer(
    conn: &mut DbConnection,
    answer: i64,
    links: &ItemLinks,
) -> Result<(), BizError> {
    let tx = begin(conn)?;
    let (sale, line) = repo::cancel_answer(&tx, answer)?
        .ok_or_else(|| BizError::NotFound("効いている店の答え".to_string()))?;
    if line.is_some() {
        settle(&tx, &BTreeSet::from([sale]), links)?;
    }
    commit(tx)
}

// ---- 求め直し

fn find_product(conn: &DbConnection, code: &str) -> Result<Option<Product>, BizError> {
    Ok(product_repo::find_by_product_code(conn, code)?.map(|found| found.product))
}

fn item_of(product: Product) -> Item {
    Item {
        kind: stock_unit_kind(product.stock_unit),
        code: product.product_code,
    }
}

/// 効いている、行への店の答え
fn saved_moves(conn: &DbConnection, sale: &str, line: &str) -> Result<Option<Moves>, BizError> {
    let answer = repo::find_line_answer(conn, sale, line)?;
    answer.map(|json| parse_saved(&json)).transpose()
}

fn saved_sale(conn: &DbConnection, sale: &str) -> Result<Option<SaleBody>, BizError> {
    match repo::find_document(conn, "sale", sale)? {
        None => Ok(None),
        Some(document) => match parse_saved(&document.body)? {
            DocumentBody::Sale(body) => Ok(Some(body)),
            _ => Err(unreadable()),
        },
    }
}

/// 元の行にできるのは、完了した会計の渡した行だけ
fn handed_over_line(
    conn: &DbConnection,
    sale: &str,
    line: &str,
) -> Result<Option<LineRow>, BizError> {
    Ok(repo::find_line(conn, sale, line)?.filter(|line| !line.returned))
}

/// 完了した会計の行。完了していなければ空
fn sold_lines(
    conn: &DbConnection,
    sale: &str,
    links: &ItemLinks,
) -> Result<Vec<SoldLine>, BizError> {
    let Some(SaleBody {
        state: SaleState::Completed,
        lines,
        ..
    }) = saved_sale(conn, sale)?
    else {
        return Ok(Vec::new());
    };
    lines
        .into_iter()
        .map(|body| {
            let product = body.item_id.as_ref().and_then(|item| links.get(item));
            Ok(SoldLine {
                sale_id: sale.to_string(),
                item: match product {
                    Some(code) => find_product(conn, code)?.map(item_of),
                    None => None,
                },
                answer: saved_moves(conn, sale, &body.line_id)?,
                body,
            })
        })
        .collect()
}

/// レジの商品と品の対応を足したら、同じ transaction で呼ぶ。まだ決まらない行がある会計を求め直す。
///
/// 読み直しでは求め直さない。前と同じ内容の会計を飛ばすからだ
pub(crate) fn settle_open(tx: &Transaction<'_>, links: &ItemLinks) -> Result<(), BizError> {
    let open = repo::list_ask_lines(tx)?.into_iter();
    settle(tx, &open.map(|line| line.sale_id).collect(), links)
}

/// 渡された会計に、その行を指す返品の会計を加えて、写しを作り直す。
///
/// 元の行は渡した行だけなので、返品の先に返品は続かない。
fn settle(
    tx: &Transaction<'_>,
    sales: &BTreeSet<String>,
    links: &ItemLinks,
) -> Result<(), BizError> {
    let mut scope = sales.clone();
    for sale in sales {
        scope.extend(repo::list_returning_sales(tx, sale)?);
    }
    // 部門は原記録から作り直せないので、品が同じ間は持ち越す（SPEC-REG-D3）
    let mut before = HashMap::new();
    let (mut handed_over, mut returned) = (Vec::new(), Vec::new());
    for sale in &scope {
        for line in repo::list_lines(tx, sale)? {
            let kept = line.product_code.zip(line.department_id);
            before.insert((line.sale_id, line.line_id), kept);
        }
        repo::delete_copies(tx, sale)?;
        write_sale(tx, sale)?;
        for line in sold_lines(tx, sale, links)? {
            match line.body.direction {
                Direction::HandedOver => handed_over.push(line),
                Direction::Returned => returned.push(line),
            }
        }
    }
    // 戻った行は、元の行を書き終えてから決める
    for line in handed_over.iter().chain(&returned) {
        let outcome = match &line.body.original {
            Some(OriginalLine {
                sale_id,
                line_id: Some(line_id),
            }) => outcome::of_return(line, source_of(tx, sale_id, line_id)?.as_ref()),
            _ => outcome::of_line(line),
        };
        write_line(tx, line, outcome, &before)?;
    }
    Ok(())
}

fn source_of(conn: &DbConnection, sale: &str, line: &str) -> Result<Option<Source>, BizError> {
    let Some(row) = handed_over_line(conn, sale, line)? else {
        return Ok(None);
    };
    let item = match &row.product_code {
        Some(code) => find_product(conn, code)?.map(item_of),
        None => None,
    };
    Ok(Some(Source {
        item,
        outcome: row.outcome,
    }))
}

/// 完了した会計の 1 行と、まだ届いていない受取の行
fn write_sale(tx: &Transaction<'_>, sale_id: &str) -> Result<(), BizError> {
    let Some(SaleBody {
        state: SaleState::Completed,
        completed_at: Some(completed_at),
        late_entry,
        lines,
    }) = saved_sale(tx, sale_id)?
    else {
        return Ok(());
    };
    let completed_on = jst_day(&completed_at)?;
    let mut payments = Vec::new();
    for document in repo::list_payment_documents(tx, sale_id)? {
        match parse_saved(&document.body)? {
            DocumentBody::Payment(payment) => payments.push(payment),
            _ => return Err(unreadable()),
        }
    }
    let unlisted = book::unlisted_yen(&lines, &payments)?;
    if unlisted > 0 {
        let row = book::payment_row(
            "unlisted",
            sale_id,
            Some(sale_id),
            completed_on,
            None,
            unlisted,
        );
        repo::insert_payment(tx, &row)?;
    }
    // 端末の日は、支払いの状態を問わずに取る（SPEC-REG-D5）
    let offline = payments.iter().filter(|payment| payment.offline);
    let device_days = offline
        .clone()
        .filter_map(|payment| payment.device_at.as_deref())
        .map(jst_day)
        .collect::<Result<Vec<_>, _>>()?;
    let row = SaleRow {
        sale_id: sale_id.to_string(),
        completed_on,
        // 届いていない受取があれば、オフラインだったかも分からない
        day_tentative: offline.count() > 0 || unlisted > 0,
        device_on: device_days.into_iter().min(),
        late_entry,
    };
    Ok(repo::save_sale(tx, &row)?)
}

fn write_line(
    tx: &Transaction<'_>,
    line: &SoldLine,
    outcome: Outcome,
    before: &HashMap<(String, String), Option<(String, i64)>>,
) -> Result<(), BizError> {
    let body = &line.body;
    let key = (line.sale_id.clone(), body.line_id.clone());
    let department_id = match (&outcome.product, before.get(&key)) {
        (None, _) => None,
        (Some(code), Some(Some((kept, department)))) if kept == code => Some(*department),
        // ponytail: 品が替われば、その時の部門になる。前の品の部門が要るなら、品ごとに残す
        (Some(code), _) => {
            let product = find_product(tx, code)?.ok_or(DbError::NotFound)?;
            Some(product.department_id)
        }
    };
    let (state, reason, moves) = match outcome.moves {
        Ok(moves) if moves.is_empty() => ("no_stock", None, moves),
        Ok(moves) => ("moves", None, moves),
        Err(reason) => ("ask", Some(reason.code()), Vec::new()),
    };
    repo::insert_line(
        tx,
        &LineRow {
            sale_id: line.sale_id.clone(),
            line_id: body.line_id.clone(),
            returned: body.direction == Direction::Returned,
            original_sale_id: body.original.as_ref().map(|line| line.sale_id.clone()),
            original_line_id: body.original.as_ref().and_then(|line| line.line_id.clone()),
            amount_yen: body.amount_yen,
            discount_yen: body.discount_yen,
            product_code: outcome.product,
            department_id,
            stock_quantity: outcome.quantity,
            outcome: state.to_string(),
            ask_reason: reason.map(str::to_string),
        },
    )?;
    Ok(repo::insert_moves(
        tx,
        &line.sale_id,
        &body.line_id,
        &moves,
    )?)
}
