//! Square の会計を読んで保存する 1 回分（28、SPEC-SQR-D6。D-194 の L4b）
//!
//! DB と通信の順だけを決める。読む範囲と訳は `io::square_sales`、保存は `register_sales`（34）が持つ。

#[cfg(test)]
pub(crate) mod tests;

use super::register_items;
use super::register_link::{self, with_db, LinkError, LinkState};
use super::register_sales::{self, DaySpan, ReadEnd};
use crate::db::DbConnection;
use crate::io::square_api::Request;
use crate::io::square_sales::{read_new, read_older, BadReply, Shop};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use std::sync::{Mutex, PoisonError};

/// 店が Square に替えると決めた月の初め。2026-12-01 の日本時間 0 時（SPEC-SQR-D1）
const START: NaiveDateTime = NaiveDate::from_ymd_opt(2026, 11, 30)
    .unwrap()
    .and_hms_opt(15, 0, 0)
    .unwrap();

const JST: FixedOffset = FixedOffset::east_opt(9 * 60 * 60).unwrap();

/// 読取りの順番。持つ間だけ読む。重なった要求は、前の回が終わってから自分で読む
static TURN: Mutex<()> = Mutex::new(());

pub(crate) enum Part {
    /// 前に読み終えた所から先
    New,
    /// 古い範囲を 1 つ
    Older,
}

/// 中身を残さず、形が違ったことだけを書く。通信は成功しているので、`square_api` は何も書かない
impl From<BadReply> for LinkError {
    fn from(_: BadReply) -> Self {
        tracing::warn!("レジの会計の応答が、知っている形ではありません");
        Self::Unreachable
    }
}

/// 1 回分を読んで保存する。どこで止まっても DB は前の回のままで、次の回が同じ所から読む
pub(crate) fn read_once(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    part: Part,
    now: &dyn Fn() -> DateTime<Utc>,
) -> Result<(), LinkError> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let link = register_link::open(db, state)?;
    let started = now().with_timezone(&JST);
    let Some(before) = with_db(db, &link, |conn| register_sales::last_read(conn))? else {
        return Ok(());
    };
    let shop = Shop {
        location: link.location_id(),
        start: START.and_utc(),
        today: started.date_naive(),
    };
    let mut call = |request: &Request| Ok::<_, LinkError>(link.call(request, None, now)?);
    let mark = before.as_ref().map(|end| end.mark.as_str());
    let started = started.to_rfc3339_opts(SecondsFormat::Secs, false);
    let (reading, read_at) = match (part, &before) {
        (Part::New, _) => (Some(read_new(&mut call, &shop, mark)?), started),
        (Part::Older, Some(end)) => (
            read_older(&mut call, &shop, &end.mark)?,
            end.read_at.clone(),
        ),
        (Part::Older, None) => return Ok(()),
    };
    let Some(reading) = reading else {
        return Ok(());
    };
    let days = reading.unreadable.into_iter();
    let end = ReadEnd {
        mark: reading.mark,
        unreadable: days.map(|(from, to)| DaySpan { from, to }).collect(),
        read_at,
    };
    with_db(db, &link, |conn| {
        // 読む間にバックアップを戻していれば、保存しない。新しい印だけが入ると、間の会計が抜ける
        if register_sales::last_read(conn)? != before {
            return Ok(());
        }
        // 対応は保存の直前に読む。読む間に店が結んだ商品が、未決のまま残らない
        let links = register_items::links(conn)?;
        register_sales::receive(conn, reading.docs, &end, &links)
    })?;
    Ok(())
}
