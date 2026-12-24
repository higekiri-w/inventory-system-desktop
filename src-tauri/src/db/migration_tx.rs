//! Migration transaction failure handling shared by schema migrations.
//!
//! `docs/function-design/22-mnt-migration.md` §3.2 MNT-03-D1 に基づく。

use super::DbError;
use rusqlite::Connection;

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailurePoint {
    Rollback,
    Commit,
}

#[cfg(test)]
thread_local! {
    static FAILURES: std::cell::RefCell<Vec<FailurePoint>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
pub(crate) struct FailureGuard {
    previous: Vec<FailurePoint>,
}

#[cfg(test)]
impl Drop for FailureGuard {
    fn drop(&mut self) {
        FAILURES.with(|failures| {
            *failures.borrow_mut() = std::mem::take(&mut self.previous);
        });
    }
}

#[cfg(test)]
pub(crate) fn fail_operations(operations: &[FailurePoint]) -> FailureGuard {
    let previous = FAILURES.with(|failures| failures.replace(operations.to_vec()));
    FailureGuard { previous }
}

#[cfg(test)]
fn should_fail(operation: FailurePoint) -> bool {
    FAILURES.with(|failures| failures.borrow().contains(&operation))
}

#[cfg(test)]
fn injected_error(operation: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidParameterName(format!("injected {operation} failure"))
}

fn execute_rollback(conn: &Connection) -> Result<(), rusqlite::Error> {
    #[cfg(test)]
    if should_fail(FailurePoint::Rollback) {
        return Err(injected_error("ROLLBACK"));
    }
    conn.execute_batch("ROLLBACK;")
}

fn execute_commit(conn: &Connection) -> Result<(), rusqlite::Error> {
    #[cfg(test)]
    if should_fail(FailurePoint::Commit) {
        return Err(injected_error("COMMIT"));
    }
    conn.execute_batch("COMMIT;")
}

pub(crate) fn rollback_after_error(conn: &Connection, original: String) -> DbError {
    match execute_rollback(conn) {
        Ok(()) => DbError::MigrationFailed(original),
        Err(rollback_error) => {
            tracing::error!(
                error = %rollback_error,
                original_error = %original,
                "migration ROLLBACK failed; transaction state is unknown"
            );
            DbError::MigrationFailed(format!(
                "{original}（ROLLBACK も失敗: {rollback_error}、transaction 状態不明）"
            ))
        }
    }
}

pub(crate) fn commit_transaction(conn: &Connection, context: &str) -> Result<(), DbError> {
    let commit_error = match execute_commit(conn) {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    let original = format!("{context}: {commit_error}");

    tracing::error!(
        error = %commit_error,
        transaction_open = !conn.is_autocommit(),
        "migration COMMIT failed"
    );
    if conn.is_autocommit() {
        return Err(DbError::MigrationFailed(format!(
            "{original}（transaction は終了済み）"
        )));
    }

    match execute_rollback(conn) {
        Ok(()) => Err(DbError::MigrationFailed(format!(
            "{original}（ROLLBACK 成功）"
        ))),
        Err(rollback_error) => {
            tracing::error!(
                error = %rollback_error,
                commit_error = %commit_error,
                "migration ROLLBACK after COMMIT failure also failed; transaction state is unknown"
            );
            Err(DbError::MigrationFailed(format!(
                "{original}（ROLLBACK も失敗: {rollback_error}、transaction 状態不明）"
            )))
        }
    }
}
