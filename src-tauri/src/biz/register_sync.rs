//! 商品をレジへ送り、レジの商品を読む 1 回分（39、SPEC-RSYNC-D1。D-194 の L3b）
//!
//! DB と通信の順だけを決める。何を送るかは `register_items`（37）、Square との訳は `io::square_items` が持つ。
//! 読取りは同時に 1 本だけにする。`run_once` を呼ぶのは時計の thread 1 本で、`opened` もその thread だけが持つ。

#[cfg(test)]
mod tests;

use super::register_items;
use super::register_link::{self, with_db, LinkError, LinkState};
use crate::db::DbConnection;
use crate::io::square_api::Request;
use crate::io::square_items::{self, Reading, Within};
use chrono::{DateTime, TimeDelta, Utc};
use std::sync::Mutex;

/// 続けて送る長さ。大量に送っている間も、レジの側の直しを 1 分ごとに読む
const BURST: TimeDelta = TimeDelta::seconds(60);

/// 1 回読み、60 秒まで 1 点ずつ送る。返すのは、続けてよいか。
/// `opened` は、アプリを開いてから全部を 1 回読み終えたか。どこで止まっても、次の回が DB の行から続ける
pub(crate) fn run_once(
    db: &Mutex<DbConnection>,
    state: &LinkState,
    opened: &mut bool,
    now: &dyn Fn() -> DateTime<Utc>,
) -> Result<bool, LinkError> {
    let link = register_link::open(db, state)?;
    let mut call = |request: &Request, within: Within| link.call(request, within, now);
    let Some(started) = with_db(db, &link, |conn| register_items::last_read(conn))? else {
        return Ok(false);
    };
    let from = started.as_deref().filter(|_| *opened);
    let Some(reading) = square_items::read(&mut call, link.location_id(), from) else {
        return Ok(false);
    };
    let Reading {
        items,
        mut kinds,
        mark,
    } = reading;
    let saved = with_db(db, &link, |conn| {
        register_items::read(conn, items, &mark, started.as_deref())?;
        // 読む間にバックアップを戻していれば、何も保存していない
        Ok(register_items::last_read(conn)?.as_ref() == Some(&mark))
    })?;
    if saved != Some(true) {
        return Ok(false);
    }
    *opened = true;

    // 読取りの時間は入れない。入れると、回線が遅い日に 1 つも送れない。時計が戻ったときも終わる
    let start = now();
    let burst = start..start + BURST;
    while burst.contains(&now()) {
        let next = with_db(db, &link, |conn| register_items::next(conn, &mark, now()))?;
        let Some(sending) = next else {
            return Ok(false);
        };
        let Some(sending) = sending else {
            return Ok(true);
        };
        let answer = square_items::send(&mut call, link.location_id(), &mut kinds, &sending);
        let go = with_db(db, &link, |conn| {
            register_items::done(conn, &sending.send_key, answer)
        })?;
        if go != Some(true) {
            return Ok(false);
        }
    }
    Ok(true)
}
