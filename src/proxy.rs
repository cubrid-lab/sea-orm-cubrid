//! Proxy implementation that bridges SeaORM to `cubrid-tokio`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use cubrid_protocol::value::Value as CubridValue;
use sea_orm::{DbErr, ProxyDatabaseTrait, ProxyExecResult, ProxyRow, RuntimeErr, Statement};
use tokio::sync::{Mutex, MutexGuard};

use crate::convert::{cubrid_value_to_sea, sea_value_to_cubrid};
use crate::error::into_db_err;

type CubridError = cubrid_tokio::Error;
type CubridQueryResult = cubrid_tokio::QueryResult;

/// Async client behavior required by [`CubridProxy`].
#[async_trait]
pub trait CubridClient: Send + Sync {
    /// Execute a query and return all rows.
    async fn query(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<CubridQueryResult, CubridError>;

    /// Execute a statement and return affected row count.
    async fn execute(&mut self, sql: &str, params: &[CubridValue]) -> Result<u64, CubridError>;

    /// Commit the active transaction.
    async fn commit(&mut self) -> Result<(), CubridError>;

    /// Roll back the active transaction.
    async fn rollback(&mut self) -> Result<(), CubridError>;

    /// Ping the database server.
    async fn ping(&mut self) -> Result<String, CubridError>;

    /// Whether each statement is committed as soon as it runs.
    fn auto_commit(&self) -> bool;

    /// Set the auto-commit mode used by later statements.
    fn set_auto_commit(&mut self, auto_commit: bool);
}

#[cfg(not(tarpaulin_include))]
#[async_trait]
impl CubridClient for cubrid_tokio::Client {
    async fn query(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<CubridQueryResult, CubridError> {
        cubrid_tokio::Client::query(self, sql, params).await
    }
    async fn execute(&mut self, sql: &str, params: &[CubridValue]) -> Result<u64, CubridError> {
        cubrid_tokio::Client::execute(self, sql, params).await
    }
    async fn commit(&mut self) -> Result<(), CubridError> {
        cubrid_tokio::Client::commit(self).await
    }
    async fn rollback(&mut self) -> Result<(), CubridError> {
        cubrid_tokio::Client::rollback(self).await
    }
    async fn ping(&mut self) -> Result<String, CubridError> {
        cubrid_tokio::Client::ping(self).await
    }
    fn auto_commit(&self) -> bool {
        cubrid_tokio::Client::auto_commit(self)
    }
    fn set_auto_commit(&mut self, auto_commit: bool) {
        cubrid_tokio::Client::set_auto_commit(self, auto_commit)
    }
}

/// The client and the transaction state that belongs to its session.
struct Session<C> {
    client: C,
    /// Number of open `begin` calls; levels above the first are savepoints.
    depth: usize,
    /// Auto-commit mode to restore when the outermost transaction ends.
    auto_commit_before: bool,
    /// Why the session can no longer be used, if a transaction step failed.
    failure: Option<String>,
}

fn savepoint(depth: usize) -> String {
    format!("sea_orm_cubrid_{depth}")
}

impl<C: CubridClient> Session<C> {
    async fn begin(&mut self) {
        if self.failure.is_some() {
            return;
        }
        if self.depth == 0 {
            self.auto_commit_before = self.client.auto_commit();
            self.client.set_auto_commit(false);
        } else {
            let sql = format!("SAVEPOINT {}", savepoint(self.depth));
            let result = self.client.execute(&sql, &[]).await;
            self.record("SAVEPOINT", result.map(drop));
        }
        self.depth += 1;
    }

    async fn commit(&mut self) {
        if self.depth == 0 {
            return;
        }
        self.depth -= 1;
        // An inner commit has nothing to do: its work ends with the outer one.
        if self.depth > 0 {
            return;
        }
        if self.failure.is_none() {
            let result = self.client.commit().await;
            self.record("COMMIT", result);
        } else {
            // A step already failed: never commit a partial transaction.
            let _ = self.client.rollback().await;
        }
        self.client.set_auto_commit(self.auto_commit_before);
    }

    async fn rollback(&mut self) {
        if self.depth == 0 {
            return;
        }
        self.depth -= 1;
        if self.depth == 0 {
            // Attempted even after a failure, to release what the server holds.
            let result = self.client.rollback().await;
            self.record("ROLLBACK", result);
            self.client.set_auto_commit(self.auto_commit_before);
        } else if self.failure.is_none() {
            let sql = format!("ROLLBACK TO SAVEPOINT {}", savepoint(self.depth));
            let result = self.client.execute(&sql, &[]).await;
            self.record("ROLLBACK TO SAVEPOINT", result.map(drop));
        }
    }

    fn record(&mut self, step: &str, result: Result<(), CubridError>) {
        if let Err(error) = result {
            self.failure
                .get_or_insert_with(|| format!("{step} failed: {error}"));
        }
    }

    fn check(&self) -> Result<(), DbErr> {
        match &self.failure {
            None => Ok(()),
            Some(failure) => Err(DbErr::Conn(RuntimeErr::Internal(format!(
                "connection unusable after a failed transaction step ({failure}); \
                 the outcome of that transaction is unknown, so reconnect and verify"
            )))),
        }
    }
}

/// SeaORM proxy backend for CUBRID.
///
/// # Transactions
///
/// A transaction turns auto-commit off until it commits or rolls back; nested
/// transactions are savepoints. SeaORM's proxy interface cannot return an error
/// from `begin`, `commit` or `rollback`, so **a failed commit still returns `Ok`
/// to the caller**. The proxy instead refuses every later call, with the
/// original error, until you reconnect. Call [`ping`](ProxyDatabaseTrait::ping)
/// after a commit whose outcome matters.
///
/// The interface also does not say which transaction a statement belongs to.
/// Use one transaction at a time per connection: statements or transactions
/// issued concurrently on the same connection join the open transaction.
pub struct CubridProxy<C>
where
    C: CubridClient,
{
    session: Arc<Mutex<Session<C>>>,
    /// Transactions dropped without commit or rollback, not yet rolled back.
    dropped: AtomicUsize,
}

impl<C> fmt::Debug for CubridProxy<C>
where
    C: CubridClient,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CubridProxy").finish_non_exhaustive()
    }
}

impl<C> CubridProxy<C>
where
    C: CubridClient,
{
    /// Construct a proxy backend from an initialized CUBRID client.
    pub fn new(client: C) -> Self {
        Self {
            session: Arc::new(Mutex::new(Session {
                client,
                depth: 0,
                auto_commit_before: true,
                failure: None,
            })),
            dropped: AtomicUsize::new(0),
        }
    }

    /// Lock the session, first rolling back transactions that were dropped.
    async fn session(&self) -> MutexGuard<'_, Session<C>> {
        let mut session = self.session.lock().await;
        for _ in 0..self.dropped.swap(0, Ordering::SeqCst) {
            session.rollback().await;
        }
        session
    }

    fn convert_statement(statement: &Statement) -> (String, Vec<CubridValue>) {
        let params: Vec<CubridValue> = match &statement.values {
            Some(values) => values.iter().map(sea_value_to_cubrid).collect(),
            None => Vec::new(),
        };
        (statement.sql.clone(), params)
    }

    /// Convert driver rows into SeaORM rows, which are maps keyed by column name.
    ///
    /// A map cannot hold two values under one name, so a result with duplicate
    /// column names, or with more values in a row than column metadata entries,
    /// would silently lose values. Both cases return an error instead; alias the
    /// columns in SQL (for example `SELECT a.id AS a_id, b.id AS b_id`) to fix
    /// a duplicate.
    fn map_rows(result: cubrid_tokio::QueryResult) -> Result<Vec<ProxyRow>, DbErr> {
        let mut seen = BTreeSet::new();
        for column in &result.columns {
            if !seen.insert(column.name.as_str()) {
                return Err(DbErr::Query(RuntimeErr::Internal(format!(
                    "duplicate column name `{}` in query result; alias the columns so each name is unique",
                    column.name
                ))));
            }
        }

        let mut proxy_rows = Vec::with_capacity(result.rows.len());
        for row in &result.rows {
            if row.len() > result.columns.len() {
                return Err(DbErr::Query(RuntimeErr::Internal(format!(
                    "query result row has {} values but only {} column metadata entries",
                    row.len(),
                    result.columns.len()
                ))));
            }
            let mut values = BTreeMap::new();
            for (column, value) in result.columns.iter().zip(row) {
                let (col_name, sea_val) = cubrid_value_to_sea(value, &column.name);
                values.insert(col_name, sea_val);
            }
            proxy_rows.push(ProxyRow { values });
        }
        Ok(proxy_rows)
    }
}

#[async_trait]
impl<C> ProxyDatabaseTrait for CubridProxy<C>
where
    C: CubridClient,
{
    async fn query(&self, statement: Statement) -> Result<Vec<ProxyRow>, DbErr> {
        let (sql, params) = Self::convert_statement(&statement);
        let mut session = self.session().await;
        session.check()?;
        let result = session
            .client
            .query(&sql, &params)
            .await
            .map_err(into_db_err)?;
        Self::map_rows(result)
    }

    async fn execute(&self, statement: Statement) -> Result<ProxyExecResult, DbErr> {
        let (sql, params) = Self::convert_statement(&statement);
        let mut session = self.session().await;
        session.check()?;
        let rows_affected = session
            .client
            .execute(&sql, &params)
            .await
            .map_err(into_db_err)?;
        Ok(ProxyExecResult {
            last_insert_id: 0,
            rows_affected,
        })
    }

    async fn begin(&self) {
        self.session().await.begin().await;
    }

    async fn commit(&self) {
        self.session().await.commit().await;
    }

    async fn rollback(&self) {
        self.session().await.rollback().await;
    }

    // Called from `Drop`, which cannot await: the next call rolls back first.
    fn start_rollback(&self) {
        self.dropped.fetch_add(1, Ordering::SeqCst);
    }

    async fn ping(&self) -> Result<(), DbErr> {
        let mut session = self.session().await;
        session.check()?;
        session.client.ping().await.map_err(into_db_err)?;
        Ok(())
    }
}
