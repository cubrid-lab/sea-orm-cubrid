use std::sync::Arc;

use async_trait::async_trait;
use cubrid_protocol::{constants::DataType, types::ColumnMetaData, value::Value as CubridValue};
use sea_orm::{DbBackend, ProxyDatabaseTrait, Statement, Values};
use sea_orm_cubrid::{CubridClient, CubridProxy};
use tokio::sync::Mutex;

#[derive(Debug, Default)]
struct MockClient {
    last_sql: Option<String>,
    last_params: Vec<CubridValue>,
    commit_count: usize,
    rollback_count: usize,
    ping_count: usize,
    /// Every statement and transaction call, in order.
    log: Arc<Mutex<Vec<String>>>,
    manual_commit: bool,
    fail_commit: bool,
    query_rows: Vec<Vec<CubridValue>>,
    query_columns: Vec<ColumnMetaData>,
    affected_rows: u64,
    fail: bool,
}

#[async_trait]
impl CubridClient for MockClient {
    async fn query(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<cubrid_tokio::QueryResult, cubrid_tokio::Error> {
        self.last_sql = Some(sql.to_owned());
        self.last_params = params.to_vec();

        if self.fail {
            return Err(cubrid_tokio::Error::ConnectionClosed);
        }

        Ok(cubrid_tokio::QueryResult {
            columns: self.query_columns.clone(),
            rows: self.query_rows.clone(),
            total_count: self.query_rows.len() as i32,
        })
    }

    async fn execute(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<u64, cubrid_tokio::Error> {
        self.last_sql = Some(sql.to_owned());
        self.last_params = params.to_vec();

        if self.fail {
            return Err(cubrid_tokio::Error::ConnectionClosed);
        }

        let mode = if self.manual_commit { "manual" } else { "auto" };
        self.log.lock().await.push(format!("{mode}: {sql}"));

        Ok(self.affected_rows)
    }

    async fn commit(&mut self) -> Result<(), cubrid_tokio::Error> {
        self.commit_count += 1;
        self.log.lock().await.push("COMMIT".to_owned());
        if self.fail || self.fail_commit {
            return Err(cubrid_tokio::Error::ConnectionClosed);
        }
        Ok(())
    }

    async fn rollback(&mut self) -> Result<(), cubrid_tokio::Error> {
        self.rollback_count += 1;
        self.log.lock().await.push("ROLLBACK".to_owned());
        if self.fail {
            return Err(cubrid_tokio::Error::ConnectionClosed);
        }
        Ok(())
    }

    fn auto_commit(&self) -> bool {
        !self.manual_commit
    }

    fn set_auto_commit(&mut self, auto_commit: bool) {
        self.manual_commit = !auto_commit;
    }

    async fn ping(&mut self) -> Result<String, cubrid_tokio::Error> {
        self.ping_count += 1;
        if self.fail {
            return Err(cubrid_tokio::Error::ConnectionClosed);
        }
        Ok("11.4".to_owned())
    }
}

fn make_statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement {
        sql: sql.to_owned(),
        values: Some(Values(values)),
        db_backend: DbBackend::MySql,
    }
}

fn empty_statement(sql: &str) -> Statement {
    Statement {
        sql: sql.to_owned(),
        values: None,
        db_backend: DbBackend::MySql,
    }
}

fn col(name: &str, data_type: DataType) -> ColumnMetaData {
    ColumnMetaData {
        column_type: data_type,
        scale: 0,
        precision: 0,
        name: name.to_owned(),
        real_name: name.to_owned(),
        table_name: "t".to_owned(),
        is_nullable: true,
        default_value: String::new(),
        is_auto_increment: false,
        is_unique_key: false,
        is_primary_key: false,
        is_foreign_key: false,
    }
}

#[tokio::test]
async fn query_maps_rows_and_parameters() {
    let mock = MockClient {
        query_columns: vec![col("id", DataType::Int), col("name", DataType::String)],
        query_rows: vec![vec![
            CubridValue::Int(1),
            CubridValue::String("alpha".to_owned()),
        ]],
        ..Default::default()
    };

    let proxy = CubridProxy::new(mock);
    let stmt = make_statement(
        "SELECT id, name FROM user WHERE id = ?",
        vec![sea_orm::Value::Int(Some(1))],
    );

    let rows = proxy.query(stmt).await.expect("query should pass");
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].values.get("id"),
        Some(&sea_orm::Value::Int(Some(1)))
    );
    assert_eq!(
        rows[0].values.get("name"),
        Some(&sea_orm::Value::String(Some(Box::new("alpha".to_owned()))))
    );
}

#[tokio::test]
async fn execute_maps_rows_affected() {
    let mock = MockClient {
        affected_rows: 3,
        ..Default::default()
    };

    let proxy = CubridProxy::new(mock);
    let stmt = make_statement(
        "UPDATE user SET active = ?",
        vec![sea_orm::Value::Bool(Some(true))],
    );

    let result = proxy.execute(stmt).await.expect("execute should pass");
    assert_eq!(result.rows_affected, 3);
    assert_eq!(result.last_insert_id, 0);
}

#[tokio::test]
async fn query_error_converts_to_db_err() {
    let mock = MockClient {
        fail: true,
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);

    let err = proxy
        .query(empty_statement("SELECT 1"))
        .await
        .expect_err("query should fail");
    assert!(err.to_string().contains("Connection Error"));
}

#[tokio::test]
async fn execute_error_converts_to_db_err() {
    let mock = MockClient {
        fail: true,
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);

    let err = proxy
        .execute(empty_statement("UPDATE t SET x = 1"))
        .await
        .expect_err("execute should fail");
    assert!(err.to_string().contains("Connection Error"));
}

#[tokio::test]
async fn transaction_and_ping_methods_delegate() {
    let proxy = CubridProxy::new(MockClient::default());
    proxy.begin().await;
    proxy.commit().await;
    proxy.rollback().await;
    proxy.start_rollback();
    proxy.ping().await.expect("ping should pass");
    let debug_text = format!("{proxy:?}");
    assert!(debug_text.contains("CubridProxy"));
}

#[tokio::test]
async fn query_handles_empty_results() {
    let proxy = CubridProxy::new(MockClient::default());
    let rows = proxy
        .query(empty_statement("SELECT id FROM user"))
        .await
        .expect("query should pass");
    assert!(rows.is_empty());
}

// A row with more values than column metadata entries has values that no
// column name can reach. They used to share the key "column", so all but the
// last were dropped. The query now fails instead of losing values silently.
#[tokio::test]
async fn query_rejects_values_without_column_metadata() {
    let mock = MockClient {
        query_columns: vec![col("only_col", DataType::Int)],
        query_rows: vec![vec![
            CubridValue::Int(10),
            CubridValue::String("extra".to_owned()),
            CubridValue::String("another".to_owned()),
        ]],
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);

    let err = proxy
        .query(empty_statement("SELECT * FROM user"))
        .await
        .expect_err("values without column names must not be dropped");
    assert!(err.to_string().contains("column metadata"), "{err}");
}

// SeaORM rows are keyed by column name, so two result columns with the same
// name (for example `SELECT a.id, b.id`) cannot both be kept. The later value
// used to replace the earlier one silently. The query now fails and names the
// duplicate so the caller can alias it.
#[tokio::test]
async fn query_rejects_duplicate_column_names() {
    let mock = MockClient {
        query_columns: vec![col("id", DataType::Int), col("id", DataType::Int)],
        query_rows: vec![vec![CubridValue::Int(1), CubridValue::Int(2)]],
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);

    let err = proxy
        .query(empty_statement("SELECT a.id, b.id FROM a JOIN b"))
        .await
        .expect_err("duplicate column names must not overwrite values");
    let message = err.to_string();
    assert!(message.contains("duplicate column name"), "{message}");
    assert!(message.contains("`id`"), "{message}");
}

#[tokio::test]
async fn state_tracking_mock_receives_sql_and_params() {
    let mock = Arc::new(Mutex::new(MockClient::default()));
    let proxy = CubridProxy::new(SharedMockClient(mock.clone()));

    let stmt = make_statement(
        "DELETE FROM user WHERE id = ?",
        vec![sea_orm::Value::Int(Some(5))],
    );
    proxy.execute(stmt).await.expect("execute should pass");

    let guard = mock.lock().await;
    assert_eq!(
        guard.last_sql.as_deref(),
        Some("DELETE FROM user WHERE id = ?")
    );
    assert_eq!(guard.last_params, vec![CubridValue::Int(5)]);
}

#[derive(Debug)]
struct SharedMockClient(Arc<Mutex<MockClient>>);

#[async_trait]
impl CubridClient for SharedMockClient {
    async fn query(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<cubrid_tokio::QueryResult, cubrid_tokio::Error> {
        self.0.lock().await.query(sql, params).await
    }

    async fn execute(
        &mut self,
        sql: &str,
        params: &[CubridValue],
    ) -> Result<u64, cubrid_tokio::Error> {
        self.0.lock().await.execute(sql, params).await
    }

    async fn commit(&mut self) -> Result<(), cubrid_tokio::Error> {
        self.0.lock().await.commit().await
    }

    async fn rollback(&mut self) -> Result<(), cubrid_tokio::Error> {
        self.0.lock().await.rollback().await
    }

    async fn ping(&mut self) -> Result<String, cubrid_tokio::Error> {
        self.0.lock().await.ping().await
    }

    fn auto_commit(&self) -> bool {
        self.0.try_lock().map_or(true, |mock| mock.auto_commit())
    }

    fn set_auto_commit(&mut self, auto_commit: bool) {
        if let Ok(mut mock) = self.0.try_lock() {
            mock.set_auto_commit(auto_commit);
        }
    }
}

fn logged_proxy(mock: MockClient) -> (CubridProxy<MockClient>, Arc<Mutex<Vec<String>>>) {
    let log = mock.log.clone();
    (CubridProxy::new(mock), log)
}

async fn run(proxy: &CubridProxy<MockClient>, sql: &str) {
    proxy
        .execute(empty_statement(sql))
        .await
        .expect("execute should pass");
}

#[tokio::test]
async fn a_transaction_turns_auto_commit_off_until_it_ends() {
    let (proxy, log) = logged_proxy(MockClient::default());

    proxy.begin().await;
    run(&proxy, "a").await;
    proxy.commit().await;
    proxy.begin().await;
    run(&proxy, "b").await;
    proxy.rollback().await;
    run(&proxy, "c").await;
    // Without an open transaction these do nothing.
    proxy.commit().await;
    proxy.rollback().await;

    assert_eq!(
        *log.lock().await,
        ["manual: a", "COMMIT", "manual: b", "ROLLBACK", "auto: c"]
    );
}

#[tokio::test]
async fn nested_transactions_are_savepoints() {
    let (proxy, log) = logged_proxy(MockClient::default());

    proxy.begin().await;
    proxy.begin().await;
    proxy.rollback().await;
    proxy.begin().await;
    proxy.commit().await;
    proxy.commit().await;

    assert_eq!(
        *log.lock().await,
        [
            "manual: SAVEPOINT sea_orm_cubrid_1",
            "manual: ROLLBACK TO SAVEPOINT sea_orm_cubrid_1",
            "manual: SAVEPOINT sea_orm_cubrid_1",
            "COMMIT"
        ]
    );
}

#[tokio::test]
async fn a_dropped_transaction_is_rolled_back_before_the_next_statement() {
    let (proxy, log) = logged_proxy(MockClient::default());

    proxy.begin().await;
    run(&proxy, "abandoned").await;
    proxy.start_rollback();
    run(&proxy, "next").await;

    assert_eq!(
        *log.lock().await,
        ["manual: abandoned", "ROLLBACK", "auto: next"]
    );
}

// SeaORM cannot receive an error from `commit`, so every later call must.
#[tokio::test]
async fn a_failed_commit_makes_the_connection_unusable() {
    let (proxy, log) = logged_proxy(MockClient {
        fail_commit: true,
        ..Default::default()
    });

    proxy.begin().await;
    proxy.commit().await;

    for message in [
        proxy.ping().await.expect_err("ping").to_string(),
        proxy
            .execute(empty_statement("later"))
            .await
            .expect_err("execute")
            .to_string(),
        proxy
            .query(empty_statement("later"))
            .await
            .expect_err("query")
            .to_string(),
    ] {
        assert!(message.contains("COMMIT failed"), "{message}");
    }
    proxy.begin().await;
    proxy.commit().await;
    assert_eq!(
        *log.lock().await,
        ["COMMIT"],
        "nothing runs after the failure"
    );
}

#[tokio::test]
async fn ping_via_shared_mock() {
    let mock = Arc::new(Mutex::new(MockClient::default()));
    let proxy = CubridProxy::new(SharedMockClient(mock.clone()));

    proxy.ping().await.expect("ping should pass");
    {
        let guard = mock.lock().await;
        assert_eq!(guard.ping_count, 1);
    }
}

#[tokio::test]
async fn ping_error_via_proxy() {
    let mock = MockClient {
        fail: true,
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);
    let err = proxy.ping().await.expect_err("ping should fail");
    assert!(err.to_string().contains("Connection Error"));
}

#[tokio::test]
async fn execute_returns_correct_affected_rows() {
    let mock = MockClient {
        affected_rows: 42,
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);
    let stmt = make_statement(
        "INSERT INTO t VALUES (?)",
        vec![sea_orm::Value::String(Some(Box::new("val".to_owned())))],
    );
    let result = proxy.execute(stmt).await.expect("execute should pass");
    assert_eq!(result.rows_affected, 42);
    assert_eq!(result.last_insert_id, 0);
}

#[tokio::test]
async fn query_with_multiple_rows() {
    let mock = MockClient {
        query_columns: vec![col("id", DataType::Int), col("score", DataType::Float)],
        query_rows: vec![
            vec![CubridValue::Int(1), CubridValue::Float(9.5)],
            vec![CubridValue::Int(2), CubridValue::Float(8.0)],
            vec![CubridValue::Int(3), CubridValue::Float(7.3)],
        ],
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);
    let rows = proxy
        .query(make_statement("SELECT id, score FROM t", vec![]))
        .await
        .expect("query should pass");
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0].values.get("id"),
        Some(&sea_orm::Value::Int(Some(1)))
    );
    assert_eq!(
        rows[2].values.get("score"),
        Some(&sea_orm::Value::Float(Some(7.3)))
    );
}

#[tokio::test]
async fn convert_statement_with_no_values() {
    let proxy = CubridProxy::new(MockClient::default());
    let rows = proxy
        .query(empty_statement("SELECT 1"))
        .await
        .expect("query should pass");
    assert!(rows.is_empty());
}

#[tokio::test]
async fn execute_with_no_values() {
    let mock = MockClient {
        affected_rows: 1,
        ..Default::default()
    };
    let proxy = CubridProxy::new(mock);
    let result = proxy
        .execute(empty_statement("DELETE FROM t"))
        .await
        .expect("execute should pass");
    assert_eq!(result.rows_affected, 1);
}
