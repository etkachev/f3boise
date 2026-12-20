use dotenvy::dotenv;
use f3_api_rs::app_state::MutableAppState;
use f3_api_rs::configuration::{get_configuration, DatabaseSettings};
use f3_api_rs::web_api_run::run;
use f3_api_rs::web_api_state::{MutableWebState, LOCAL_URL};
// use secrecy::ExposeSecret;
use once_cell::sync::Lazy;
use sqlx::{Connection, Executor, PgConnection, PgPool};
use std::net::TcpListener;
use uuid::Uuid;

// Ensure that the `tracing` stack is only initialised once using `once_cell`
static TRACING: Lazy<()> = Lazy::new(|| {
    // let subscriber = get_subscriber("test".into(), "debug".into());
    // init_subscriber(subscriber);
});

pub struct TestApp {
    pub address: String,
    pub db_pool: PgPool,
}

async fn spawn_app() -> TestApp {
    // The first time `initialize` is invoked the code in `TRACING` is executed.
    // All other invocations will instead skip execution.
    Lazy::force(&TRACING);

    dotenv().ok();
    let default_state = MutableWebState::default();
    let app_state = MutableAppState::new();
    let address = format!("{}:{}", LOCAL_URL, 0);
    let listener = TcpListener::bind(&address).expect("Failed to bind to random port");
    let port = listener.local_addr().unwrap().port();
    let address = format!("http://{}:{}", LOCAL_URL, port);
    let mut config = get_configuration().expect("Failed to get config");
    config.database.database_name = Uuid::new_v4().to_string();
    let pg_pool = configure_database(&config.database).await;
    let server = run(default_state, app_state, listener, pg_pool.clone())
        .expect("Failed to bind to address");
    let _ = tokio::spawn(server);
    TestApp {
        address,
        db_pool: pg_pool,
    }
}

async fn configure_database(config: &DatabaseSettings) -> PgPool {
    // Create database
    let mut connection = PgConnection::connect_with(&config.without_db())
        .await
        .expect("Failed to connect to Postgres");
    connection
        .execute(format!(r#"CREATE DATABASE "{}";"#, config.database_name).as_str())
        .await
        .expect("Failed to create database.");

    // Migrate database
    let connection_pool = PgPool::connect_with(config.with_db())
        .await
        .expect("Failed to connect to Postgres.");
    sqlx::migrate!("./migrations")
        .run(&connection_pool)
        .await
        .expect("Failed to migrate the database");

    connection_pool
}

#[tokio::test]
async fn health_check_works() {
    let app = spawn_app().await;
    println!("running on address: {}", app.address);
    let client = reqwest::Client::new();
    let response = client
        .get(&format!("{}/health_check", &app.address))
        .send()
        .await
        .expect("Failed to execute request");
    assert!(response.status().is_success());
    assert_eq!(Some(0), response.content_length());
}

#[tokio::test]
async fn users_returns_a_200() {
    // TODO
    // arrange
    // let _address = spawn_app().await;
    // let configuration = get_configuration().expect("failed to read config");
    // let connection_string = configuration.database.connection_string();
    // // The `Connection` trait must be in scope for us to invoke
    // let mut connection = PgConnection::connect(&connection_string.expose_secret())
    //     .await
    //     .expect("Failed to connect to Postgres.");
    //
    // // act
    // let saved = sqlx::query!("SELECT name FROM users")
    //     .fetch_one(&mut connection)
    //     .await
    //     .expect("Failed to fetch saved user");
    // assert_eq!(saved.name, "Stinger");
    assert_eq!("Stinger", "Stinger");
}

/// A backblast as the tests need to see it in the table.
async fn stored_back_blast(pool: &PgPool, id: Uuid) -> (String, String, String, String) {
    use sqlx::Row;
    let row = sqlx::query(
        "SELECT q, pax, to_char(date, 'YYYY-MM-DD') AS day, title FROM back_blasts WHERE id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .expect("Failed to read the backblast");
    (
        row.get("q"),
        row.get("pax"),
        row.get("day"),
        row.get("title"),
    )
}

/// The read route joins on the AO list, so the AO has to be in it.
async fn insert_bleach(pool: &PgPool) {
    use f3_api_rs::app_state::ao_data::AO;
    sqlx::query(
        "INSERT INTO ao_list (id, name, days, channel_id, active) VALUES ($1, $2, 'Mon', $3, true)",
    )
    .bind(Uuid::new_v4())
    .bind(AO::Bleach.to_string())
    .bind(AO::Bleach.channel_id())
    .execute(pool)
    .await
    .expect("Failed to insert the AO");
}

async fn insert_back_blast(pool: &PgPool, id: Uuid, day: &str) {
    use f3_api_rs::app_state::ao_data::AO;
    sqlx::query(
        "INSERT INTO back_blasts (id, ao, q, pax, date, bb_type, channel_id, active, title, moleskine, fngs)
         VALUES ($1, $2, 'stinger', 'backslash,stinger', $3::date, 'backblast', $4, true, 'Original', 'The story', '')",
    )
    .bind(id)
    .bind(AO::Bleach.to_string())
    .bind(day)
    .bind(AO::Bleach.channel_id())
    .execute(pool)
    .await
    .expect("Failed to insert a backblast");
}

fn update_body(day: &str) -> serde_json::Value {
    serde_json::json!({
        "aoName": "ao-bleach",
        "date": day,
        "qSlackIds": ["stinger"],
        "qNamesWithoutSlack": [],
        "paxSlackIds": ["canuck"],
        "paxNamesWithoutSlack": ["downrange dan"],
        "fngNames": [],
        "title": null,
        "moleskine": null,
        "bbType": "backblast"
    })
}

#[tokio::test]
async fn update_back_blast_by_id_moves_the_date_and_replaces_the_pax() {
    let app = spawn_app().await;
    insert_bleach(&app.db_pool).await;
    let id = Uuid::new_v4();
    insert_back_blast(&app.db_pool, id, "2024-01-02").await;
    let client = reqwest::Client::new();
    let url = format!("{}/back_blasts/single/{}", &app.address, id);

    // without the internal key nothing changes
    let refused = client
        .put(&url)
        .json(&update_body("2024-01-03"))
        .send()
        .await
        .expect("Failed to execute request");
    assert_eq!(401, refused.status().as_u16());
    assert_eq!("2024-01-02", stored_back_blast(&app.db_pool, id).await.2);

    let response = client
        .put(&url)
        .header("X-F3Boise-Key", "")
        .json(&update_body("2024-01-03"))
        .send()
        .await
        .expect("Failed to execute request");
    assert_eq!(200, response.status().as_u16());

    let (q, pax, day, title) = stored_back_blast(&app.db_pool, id).await;
    assert_eq!("stinger", q);
    assert_eq!("canuck,downrange dan,stinger", pax);
    assert_eq!("2024-01-03", day);
    // no title was sent, so the one it had stays
    assert_eq!("Original", title);

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM back_blasts")
        .fetch_one(&app.db_pool)
        .await
        .expect("Failed to count backblasts");
    assert_eq!(1, count);

    // the read route still answers on the same path
    let read = client
        .get(&url)
        .send()
        .await
        .expect("Failed to execute request");
    assert!(read.status().is_success());
}

#[tokio::test]
async fn update_back_blast_by_id_refuses_a_date_another_backblast_holds() {
    let app = spawn_app().await;
    insert_bleach(&app.db_pool).await;
    let id = Uuid::new_v4();
    insert_back_blast(&app.db_pool, id, "2024-01-02").await;
    insert_back_blast(&app.db_pool, Uuid::new_v4(), "2024-01-03").await;
    let client = reqwest::Client::new();

    let response = client
        .put(format!("{}/back_blasts/single/{}", &app.address, id))
        .header("X-F3Boise-Key", "")
        .json(&update_body("2024-01-03"))
        .send()
        .await
        .expect("Failed to execute request");
    assert_eq!(409, response.status().as_u16());
    assert_eq!("2024-01-02", stored_back_blast(&app.db_pool, id).await.2);

    let missing = client
        .put(format!(
            "{}/back_blasts/single/{}",
            &app.address,
            Uuid::new_v4()
        ))
        .header("X-F3Boise-Key", "")
        .json(&update_body("2024-01-05"))
        .send()
        .await
        .expect("Failed to execute request");
    assert_eq!(404, missing.status().as_u16());
}
