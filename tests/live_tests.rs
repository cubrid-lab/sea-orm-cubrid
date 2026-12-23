//! Tests against a real CUBRID server.
//!
//! Run with `CUBRID_DSN=... cargo test --test live_tests -- --ignored`.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait};

fn sql(text: impl Into<String>) -> Statement {
    Statement::from_string(DbBackend::MySql, text)
}

async fn setup(table: &str) -> DatabaseConnection {
    let dsn = std::env::var("CUBRID_DSN").expect("live tests need CUBRID_DSN");
    let db = sea_orm_cubrid::connect(&dsn).await.expect("connect");
    for statement in [
        format!("DROP TABLE IF EXISTS {table}"),
        format!("CREATE TABLE {table} (id INT AUTO_INCREMENT PRIMARY KEY, v INT)"),
    ] {
        db.execute(sql(statement)).await.expect("setup");
    }
    db
}

async fn values(db: &DatabaseConnection, table: &str) -> Vec<i32> {
    db.query_all(sql(format!("SELECT v FROM {table} ORDER BY v")))
        .await
        .expect("select")
        .iter()
        .map(|row| row.try_get::<i32>("", "v").expect("v"))
        .collect()
}

fn insert(table: &str, value: i32) -> Statement {
    sql(format!("INSERT INTO {table} (v) VALUES ({value})"))
}

#[tokio::test]
#[ignore = "needs a CUBRID server"]
async fn commit_keeps_and_rollback_discards() {
    let table = "so_live_tx";
    let db = setup(table).await;

    let txn = db.begin().await.expect("begin");
    txn.execute(insert(table, 1)).await.expect("insert");
    txn.commit().await.expect("commit");

    let txn = db.begin().await.expect("begin");
    txn.execute(insert(table, 2)).await.expect("insert");
    txn.rollback().await.expect("rollback");

    assert_eq!(values(&db, table).await, [1]);
    db.execute(sql(format!("DROP TABLE {table}")))
        .await
        .expect("drop");
}

#[tokio::test]
#[ignore = "needs a CUBRID server"]
async fn nested_and_dropped_transactions_keep_only_committed_work() {
    let table = "so_live_nested";
    let db = setup(table).await;

    let outer = db.begin().await.expect("begin");
    outer.execute(insert(table, 1)).await.expect("insert");
    let inner = outer.begin().await.expect("savepoint");
    inner.execute(insert(table, 2)).await.expect("insert");
    inner.rollback().await.expect("rollback to savepoint");
    let inner = outer.begin().await.expect("savepoint");
    inner.execute(insert(table, 3)).await.expect("insert");
    inner.commit().await.expect("inner commit");
    outer.commit().await.expect("commit");

    {
        let dropped = db.begin().await.expect("begin");
        dropped.execute(insert(table, 4)).await.expect("insert");
    }

    assert_eq!(values(&db, table).await, [1, 3]);
    db.execute(sql(format!("DROP TABLE {table}")))
        .await
        .expect("drop");
}

// Known limitation (#33): the proxy reports no generated id, so SeaORM's MySQL
// insert path treats a stored row as not inserted.
#[tokio::test]
#[ignore = "needs a CUBRID server"]
async fn no_generated_id_is_reported() {
    let table = "so_live_id";
    let db = setup(table).await;

    let result = db.execute(insert(table, 7)).await.expect("insert");

    assert_eq!(result.rows_affected(), 1);
    assert_eq!(result.last_insert_id(), 0);
    assert_eq!(values(&db, table).await, [7]);
    db.execute(sql(format!("DROP TABLE {table}")))
        .await
        .expect("drop");
}

#[tokio::test]
#[ignore = "needs a CUBRID server"]
async fn zoned_values_keep_their_zone() {
    let dsn = std::env::var("CUBRID_DSN").expect("live tests need CUBRID_DSN");
    let db = sea_orm_cubrid::connect(&dsn).await.expect("connect");
    let row = db
        .query_one(sql(
            "SELECT DATETIMETZ'2026-12-22 09:30:00.123 -05:00' AS zoned",
        ))
        .await
        .expect("select")
        .expect("one row");
    let text: String = row.try_get("", "zoned").expect("zoned");
    assert_eq!(text, "2026-12-22 09:30:00.123 -05:00");
}
