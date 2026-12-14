//! 入庫の下書き。状態の遷移は BIZ-02 が決め、ここでは保存済みの版と状態を比較する。
use super::{DbConnection, DbError};
use rusqlite::{params, OptionalExtension, Transaction};

pub(crate) struct Saved {
    pub state: String,
    pub revision: i64,
    pub updated_at: String,
    pub format: i64,
    pub payload: String,
    pub request_key: Option<String>,
    pub request: Option<String>,
    pub record_id: Option<i64>,
    pub result: Option<String>,
}

pub(crate) fn load(conn: &DbConnection, id: &str) -> Result<Option<Saved>, DbError> {
    Ok(conn
        .query_row(
            "SELECT state, revision, updated_at, format_version, payload,
                    request_key, request_json, record_id, result_json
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
                    request_key: r.get(5)?,
                    request: r.get(6)?,
                    record_id: r.get(7)?,
                    result: r.get(8)?,
                })
            },
        )
        .optional()?)
}

pub(crate) fn list_ids(
    conn: &DbConnection,
    state: &str,
    additional: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<Vec<String>, DbError> {
    let mut stmt = conn.prepare(
        "SELECT draft_id FROM receiving_drafts
         WHERE state IN (?1, ?2)
         ORDER BY updated_at DESC, draft_id
         LIMIT ?3 OFFSET ?4",
    )?;
    let ids = stmt.query_map(params![state, additional, limit, offset], |r| r.get(0))?;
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
    request: Option<(&str, &str)>,
) -> Result<bool, DbError> {
    let (key, json) = request.unzip();
    let now = chrono::Local::now().format(NOW).to_string();
    let n = tx.execute(
        "UPDATE receiving_drafts
         SET state = ?1, revision = revision + 1, updated_at = ?2,
             request_key = ?3, request_json = ?4
         WHERE draft_id = ?5 AND revision = ?6 AND state = ?7 AND format_version = 1",
        params![to, now, key, json, id, revision, from],
    )?;
    Ok(n == 1)
}

pub(crate) fn finish(
    tx: &Transaction<'_>,
    id: &str,
    revision: i64,
    key: &str,
    record_id: i64,
    result: &str,
) -> Result<bool, DbError> {
    let now = chrono::Local::now().format(NOW).to_string();
    let n = tx.execute(
        "UPDATE receiving_drafts
         SET state = 'committed', revision = revision + 1, updated_at = ?1,
             record_id = ?2, result_json = ?3
         WHERE draft_id = ?4 AND revision = ?5 AND state = 'pending'
           AND request_key = ?6 AND format_version = 1",
        params![now, record_id, result, id, revision, key],
    )?;
    Ok(n == 1)
}

pub(crate) fn has_request(conn: &DbConnection, key: &str) -> Result<bool, DbError> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM receiving_drafts WHERE request_key=?1)",
        [key],
        |r| r.get(0),
    )?)
}
