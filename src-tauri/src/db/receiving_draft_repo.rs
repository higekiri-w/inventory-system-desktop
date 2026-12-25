//! 入庫の下書き。状態の遷移は BIZ-02 が決め、ここでは保存済みの版と状態を比較する。
use super::{DbConnection, DbError};
use rusqlite::{params, OptionalExtension, Transaction};

pub(crate) struct Saved {
    pub state: String,
    pub revision: i64,
    pub updated_at: String,
    pub format: i64,
    pub payload: String,
    pub record_id: Option<i64>,
    pub result: Option<String>,
}

pub(crate) fn load(conn: &DbConnection, id: &str) -> Result<Option<Saved>, DbError> {
    Ok(conn
        .query_row(
            "SELECT state, revision, updated_at, format_version, payload,
                    record_id, result_json
             FROM receiving_drafts
             WHERE draft_id = ?1",
            [id],
            |r| {
                Ok(Saved {
                    state: r.get(0)?,
                    revision: r.get(1)?,
                    updated_at: r.get(2)?,
                    format: r.get(3)?,
                    payload: r.get(4)?,
                    record_id: r.get(5)?,
                    result: r.get(6)?,
                })
            },
        )
        .optional()?)
}

pub(crate) fn list_ids(
    conn: &DbConnection,
    state: &str,
    offset: i64,
    limit: i64,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT draft_id FROM receiving_drafts
         WHERE state = ?1
         ORDER BY updated_at DESC, draft_id
         LIMIT ?2 OFFSET ?3",
    )?;
    let ids = stmt.query_map(params![state, limit, offset], |r| r.get(0))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

const NOW: &str = "%Y-%m-%dT%H:%M:%S%.3f";

pub(crate) fn save(
    tx: &Transaction<'_>,
    id: &str,
    revision: i64,
    payload: &str,
) -> Result<bool, DbError> {
    let now = chrono::Local::now().format(NOW).to_string();
    let n = if revision == 0 {
        tx.execute(
            "INSERT INTO receiving_drafts
                 (draft_id, revision, updated_at, state, format_version, payload)
             VALUES (?1, 1, ?2, 'editing', 1, ?3)
             ON CONFLICT(draft_id) DO NOTHING",
            params![id, now, payload],
        )?
    } else {
        tx.execute(
            "UPDATE receiving_drafts
             SET payload = ?1, revision = revision + 1, updated_at = ?2
             WHERE draft_id = ?3 AND revision = ?4 AND state = 'editing' AND format_version = 1",
            params![payload, now, id, revision],
        )?
    };
    Ok(n == 1)
}

pub(crate) fn transition(
    tx: &Transaction<'_>,
    id: &str,
    revision: i64,
    from: &str,
    to: &str,
) -> Result<bool, DbError> {
    let now = chrono::Local::now().format(NOW).to_string();
    let n = tx.execute(
        "UPDATE receiving_drafts
         SET state = ?1, revision = revision + 1, updated_at = ?2
         WHERE draft_id = ?3 AND revision = ?4 AND state = ?5 AND format_version = 1",
        params![to, now, id, revision, from],
    )?;
    Ok(n == 1)
}

pub(crate) fn finish(
    tx: &Transaction<'_>,
    id: &str,
    revision: i64,
    record_id: i64,
    result: &str,
) -> Result<bool, DbError> {
    let now = chrono::Local::now().format(NOW).to_string();
    let n = tx.execute(
        "UPDATE receiving_drafts
         SET state = 'committed', revision = revision + 1, updated_at = ?1,
             record_id = ?2, result_json = ?3
         WHERE draft_id = ?4 AND revision = ?5 AND state = 'editing'
           AND format_version = 1",
        params![now, record_id, result, id, revision],
    )?;
    Ok(n == 1)
}
