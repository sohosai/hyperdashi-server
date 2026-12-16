// Exercise the UI's actual HTTP contract, including migrations and the query extractor.
use reqwest::Client;
use serde_json::{json, Value};
use std::{
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command},
    time::Duration,
};

struct Server {
    base: String,
    child: Child,
    dir: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Server {
    async fn start() -> Self {
        let dir = std::env::temp_dir().join(format!("hyperdashi-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let child = Command::new(env!("CARGO_BIN_EXE_hyperdashi-server"))
            .env("SERVER_HOST", "127.0.0.1")
            .env("SERVER_PORT", port.to_string())
            .env(
                "DATABASE_URL",
                format!("sqlite://{}/test.db", dir.display()),
            )
            .env("STORAGE_TYPE", "local")
            .env("LOCAL_STORAGE_PATH", dir.join("uploads"))
            .env("RUST_LOG", "error")
            .spawn()
            .unwrap();
        let mut server = Self {
            base: format!("http://127.0.0.1:{port}/api/v1"),
            child,
            dir,
        };
        for _ in 0..100 {
            assert!(
                server.child.try_wait().unwrap().is_none(),
                "test server exited"
            );
            if reqwest::get(format!("{}/health", server.base))
                .await
                .is_ok()
            {
                return server;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("test server did not start")
    }

    async fn request(&self, method: &str, path: &str, body: Value) -> Value {
        let mut request =
            Client::new().request(method.parse().unwrap(), format!("{}{path}", self.base));
        if !body.is_null() {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        assert!(
            status.is_success(),
            "{method} {path} failed ({status}) {text}"
        );
        serde_json::from_str(&text).unwrap_or(Value::String(text))
    }

    async fn get(&self, path: &str) -> Value {
        self.request("GET", path, Value::Null).await
    }

    async fn item(&self, name: &str) -> String {
        let item = self
            .request(
                "POST",
                "/items",
                json!({
                    "name":name,"label_id":format!("test-{name}"),"model_number":"ABC",
                    "remarks":"keep me","purchase_year":2022,"purchase_amount":500,
                    "storage_location":"A","qr_code_type":"qr","connection_names":["USB"],
                    "cable_color_pattern":["skyblue","red"]
                }),
            )
            .await;
        item["id"].as_str().unwrap().into()
    }
}

#[tokio::test]
async fn filters_and_sort_apply_before_paging_and_to_csv() {
    let api = Server::start().await;
    api.item("Beta").await;
    api.item("Alpha").await;
    let result = api
        .get("/items?sort_by=name&sort_order=asc&per_page=1")
        .await;
    assert_eq!(result["items"][0]["name"], "Alpha");
    let query = "name=bet&label_id=test-&model_number=bc&storage_location=A&purchase_year_from=2022&purchase_year_to=2022&purchase_amount_from=500&purchase_amount_to=500&is_depreciation_target=false&cable_color_pattern=red&connection_names=usb&qr_code_type=qr";
    let matches = api.get(&format!("/items?{query}")).await;
    assert_eq!(matches["total"], 1);
    let csv = api.get(&format!("/items/csv?{query}")).await;
    let text = csv.as_str().unwrap();
    assert!(text.contains("Beta") && !text.contains("Alpha"));
    for filter in [
        "name=test-",
        "model_number=Beta",
        "label_id=ABC",
        "storage_location=B",
        "purchase_year_from=2023",
        "purchase_amount_to=499",
        "is_depreciation_target=true",
        "cable_color_pattern=blue",
        "qr_code_type=none",
    ] {
        assert_eq!(
            api.get(&format!("/items?{filter}")).await["total"],
            0,
            "{filter}"
        );
    }
}

#[tokio::test]
async fn clearing_values_preserves_omitted_fields_and_zero() {
    let api = Server::start().await;
    let path = format!("/items/{}", api.item("A").await);
    let item = api
        .request(
            "PUT",
            &path,
            json!({"purchase_amount":0,"purchase_year":null,"remarks":null,"is_disposed":true}),
        )
        .await;
    assert_eq!(item["remarks"], Value::Null);
    assert_eq!(item["purchase_year"], Value::Null);
    assert_eq!(item["purchase_amount"], 0.0);
    assert_eq!(item["model_number"], "ABC");
    assert_eq!(item["is_disposed"], true);
}

#[tokio::test]
async fn move_and_detach() {
    let api = Server::start().await;
    let id = api.item("A").await;
    let other = api.item("B").await;
    api.request(
        "POST",
        "/containers",
        json!({"id":"C","name":"Box","location":"Shelf"}),
    )
    .await;
    api.request(
        "PUT",
        "/items/bulk/container",
        json!({"container_id":"C","ids":[id,other]}),
    )
    .await;
    let moved = api.get("/items?container_id=C").await;
    assert_eq!(moved["total"], 2);
    assert_eq!(moved["items"][0]["storage_location"], "Shelf");
    let item = api
        .request(
            "PUT",
            &format!("/items/{id}"),
            json!({"storage_type":"location","container_id":null}),
        )
        .await;
    assert_eq!(item["container_id"], Value::Null);
    assert_eq!(api.get("/items?container_id=C").await["total"], 1);
}

#[tokio::test]
async fn loan_filter_by_uuid_status_and_search_and_keep_notes_on_return() {
    let api = Server::start().await;
    let id = api.item("Cable").await;
    let loan = api.request("POST","/loans",json!({"item_id":id,"student_name":"Sato","student_number":"1234","remarks":"case","loan_date":"2024-03-01"})).await;
    let path = format!("/loans?item_id={id}&active_only=true");
    let active = api.get(&path).await;
    assert_eq!(active["loans"][0]["item_name"], "Cable");
    assert!(loan["loan_date"]
        .as_str()
        .unwrap()
        .starts_with("2024-03-01"));
    assert_eq!(api.get("/loans?search=absent").await["total"], 0);
    for term in ["cable", "sat", "234"] {
        assert_eq!(api.get(&format!("/loans?search={term}")).await["total"], 1);
    }
    let returned = api
        .request("POST", &format!("/loans/{}/return", loan["id"]), json!({}))
        .await;
    assert_eq!(returned["remarks"], "case");
    assert_eq!(api.get(&path).await["total"], 0);
    assert_eq!(api.get("/loans?active_only=false").await["total"], 1);
    assert_eq!(api.get(&format!("/items/{id}")).await["is_on_loan"], false);
}

#[tokio::test]
async fn cable_color_ids_are_unique_and_editable() {
    let api = Server::start().await;
    let list = api.get("/cable_colors").await;
    let colors = list["cable_colors"].as_array().unwrap();
    let ids: std::collections::HashSet<_> = colors
        .iter()
        .map(|color| color["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), colors.len());
    let color = api
        .request(
            "POST",
            "/cable_colors",
            json!({"name":"test","hex_code":"#aa9900"}),
        )
        .await;
    let path = format!("/cable_colors/{}", color["id"]);
    let edited = api.request("PUT", &path, json!({"name":"renamed"})).await;
    assert_eq!(edited["name"], "renamed");
    api.request("DELETE", &path, Value::Null).await;
    assert_eq!(api.get("/cable_colors").await["total"], list["total"]);
}

#[tokio::test]
async fn a_missing_item_rolls_back_the_whole_move() {
    let api = Server::start().await;
    let id = api.item("A").await;
    api.request(
        "POST",
        "/containers",
        json!({"id":"C","name":"Box","location":"Shelf"}),
    )
    .await;
    let response = Client::new()
        .put(format!("{}/items/bulk/container", api.base))
        .json(&json!({"container_id":"C","ids":[id,uuid::Uuid::new_v4()]}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    assert_eq!(api.get("/items?container_id=C").await["total"], 0);
    assert_eq!(
        api.get(&format!("/items/{id}")).await["storage_location"],
        "A"
    );
}

#[tokio::test]
async fn checked_out_items_cannot_be_checked_out_again_and_history_is_paged() {
    let api = Server::start().await;
    let id = api.item("Recorder").await;
    let body = json!({"item_id":id,"student_name":"Sato","student_number":"1234"});
    let client = Client::new();
    let checkout = || {
        client
            .post(format!("{}/loans", api.base))
            .json(&body)
            .send()
    };
    let (first, second) = tokio::join!(checkout(), checkout());
    let (accepted, rejected) = match (first.unwrap(), second.unwrap()) {
        (a, b) if a.status().is_success() => (a, b),
        (a, b) => (b, a),
    };
    assert!(accepted.status().is_success());
    assert_eq!(rejected.status(), 400);
    let loan = accepted.json::<Value>().await.unwrap();
    api.request("POST", &format!("/loans/{}/return", loan["id"]), json!({}))
        .await;
    for n in 0..20 {
        let loan = api
            .request(
                "POST",
                "/loans",
                json!({
                    "item_id":id,"student_number":"1234","student_name":format!("Sato-{n:02}"),
                }),
            )
            .await;
        api.request("POST", &format!("/loans/{}/return", loan["id"]), json!({}))
            .await;
    }
    let result = api.get("/loans?active_only=false&search=sato&sort_by=student_name&sort_order=asc&page=2&per_page=20").await;
    assert_eq!(result["total"], 21);
    assert_eq!(result["loans"].as_array().unwrap().len(), 1);
    assert_eq!(result["loans"][0]["student_name"], "Sato-19");
}
