//! The sidebar: components, their contents and who may do what.
use fan_tests::{Page, Value, World, json, now, sqlx};
use futures_util::future::join_all;

async fn two() -> (Page, Page, String) {
    let world = World::start().await;
    let ann = world.boss().await;
    let bob = world.newcomer(&ann, "bob", 1).await;
    let chat = ann.chat_with(&bob.id()).await;
    bob.chat_with(&ann.id()).await;
    (ann, bob, chat)
}
async fn place_of(page: &Page, chat: &str, name: &str) -> String {
    page.until_chat(chat, name, |c| c.placed(name).map(|p| p["id"].as_str().unwrap().to_owned())).await
}
async fn write(page: &Page, place: &str, edits: Value) -> String {
    page.post(&format!("/placements/{place}/items"), json!({"edits": edits})).await["change"].as_str().unwrap().to_owned()
}
async fn items(page: &Page, place: &str) -> Vec<Value> {
    page.get(&format!("/placements/{place}/items")).await["items"].as_array().unwrap().clone()
}
async fn one(page: &Page, place: &str, id: &str) -> Option<Value> {
    items(page, place).await.into_iter().find(|i| i["id"] == id).map(|i| i["body"].clone())
}
fn component(format: i64, field: &str) -> Value {
    json!({"fan": 1, "html": "<div id=app></div>", "manifest": {"name": "记账", "icon": "wallet", "color": 152, "format": format,
        "collections": {"rows": {"title": field, "fields": {field: {"type": "text", "required": true}}}}, "summary": [{"collection": "rows", "text": "{n} 笔"}]}})
}

#[tokio::test]
async fn everybody_fills_the_same_list() {
    let (ann, bob, chat) = two().await;
    let place = place_of(&ann, &chat, "待办").await;
    assert_eq!(place_of(&bob, &chat, "待办").await, place);
    write(&ann, &place, json!([{"collection": "tasks", "id": "a", "fields": {"title": "买菜", "due": "2026-01-31"}}])).await;
    bob.until_chat(&chat, "the count", |c| (c.placements[&place]["sub"] == "1 项未开始").then_some(())).await;
    // Both change the same item at once, each another field: both stay.
    let (x, y) = (
        json!([{"collection": "tasks", "id": "a", "fields": {"state": "doing"}}]),
        json!([{"collection": "tasks", "id": "a", "fields": {"who": bob.id(), "due": null}}]),
    );
    tokio::join!(write(&ann, &place, x), write(&bob, &place, y));
    let body = one(&bob, &place, "a").await.unwrap();
    assert_eq!(body, json!({"title": "买菜", "state": "doing", "who": bob.id()}));
    // Many at once, and the same sent twice.
    join_all((0..20).map(|n| {
        write(
            if n % 2 == 0 { &ann } else { &bob },
            &place,
            json!([{"collection": "tasks", "id": format!("n{}", n / 2), "fields": {"title": "同时"}}]),
        )
    }))
    .await;
    ann.until_chat(&chat, "all counted", |c| (c.placements[&place]["sub"] == "1 项进行中，10 项未开始").then_some(())).await;
    // Only what is newer comes with a version.
    let rev = ann.get(&format!("/placements/{place}/items")).await["rev"].clone();
    write(&bob, &place, json!([{"collection": "tasks", "id": "n1"}])).await;
    let news = ann.get(&format!("/placements/{place}/items?since={rev}")).await["items"].clone();
    assert!(news.as_array().unwrap().len() == 1 && news[0]["deleted"] == true && news[0]["id"] == "n1", "{news}");
    for bad in [
        json!({"title": ""}),
        json!({"title": "x", "who": "u_nobody"}),
        json!({"title": "x", "nope": 1}),
        json!({"title": "x", "images": ["f_nothing"]}),
    ] {
        ann.refused(
            "POST",
            &format!("/placements/{place}/items"),
            json!({"edits": [{"collection": "tasks", "id": "bad", "fields": bad}]}),
            422,
        )
        .await;
    }
    assert!(one(&ann, &place, "bad").await.is_none());
}

#[tokio::test]
async fn changes_can_be_taken_back() {
    let (ann, bob, chat) = two().await;
    let place = place_of(&ann, &chat, "待办").await;
    let add = |id: &str, title: &str| json!({"collection": "tasks", "id": id, "fields": {"title": title}});
    write(&ann, &place, json!([add("a", "一"), add("b", "二")])).await;
    let second = write(&bob, &place, json!([add("a", "改过"), {"collection": "tasks", "id": "b"}, add("c", "三")])).await;
    write(&ann, &place, json!([add("c", "三三")])).await;
    // What was changed since stays: only the other two go back.
    assert_eq!(ann.post("/changes/undo", json!({"changes": [second]})).await["left"], 1);
    assert_eq!(one(&ann, &place, "a").await.unwrap()["title"], "一");
    assert_eq!(one(&ann, &place, "b").await.unwrap()["title"], "二");
    assert_eq!(one(&ann, &place, "c").await.unwrap()["title"], "三三");
    let history = bob.get(&format!("/placements/{place}/history")).await["items"].as_array().unwrap().clone();
    assert!(history.len() == 4 && history.iter().any(|c| c["id"] == *second && c["undone"] == true));
}

#[tokio::test]
async fn components_come_and_go_and_the_owner_can_lock_them() {
    let (ann, bob, _) = two().await;
    let chat = ann.post("/groups", json!({"title": "一家人", "users": [bob.id()]})).await["id"].as_str().unwrap().to_owned();
    let place = place_of(&bob, &chat, "待办").await;
    write(&bob, &place, json!([{"collection": "tasks", "id": "a", "fields": {"title": "留着"}}])).await;
    bob.patch(&format!("/placements/{place}"), json!({"removed": true})).await;
    ann.until_chat(&chat, "it is gone", |c| c.placed("待办").is_none().then_some(())).await;
    ann.refused("POST", &format!("/placements/{place}/items"), json!({"edits": [{"collection": "tasks", "id": "a"}]}), 409).await;
    ann.patch(&format!("/placements/{place}"), json!({"removed": false})).await;
    assert!(one(&bob, &place, "a").await.is_some());

    ann.patch(&format!("/groups/{chat}"), json!({"panel_locked": true})).await;
    assert_eq!(bob.refused("PATCH", &format!("/placements/{place}"), json!({"removed": true}), 403).await, "owner_only");
    write(&bob, &place, json!([{"collection": "tasks", "id": "b", "fields": {"title": "内容还能改"}}])).await;
    // Whoever is not in the chat sees nothing.
    let eve = ann.world.newcomer(&ann, "eve", 0).await;
    eve.refused("GET", &format!("/placements/{place}/items"), json!({}), 404).await;
    eve.refused("POST", &format!("/placements/{place}/items"), json!({"edits": [{"collection": "tasks", "id": "a"}]}), 404).await;
}

/// Which there are is the same for everybody, how they are laid out is not.
#[tokio::test]
async fn everybody_lays_out_their_own_desk() {
    let (ann, bob, chat) = two().await;
    let (todo, album) = (place_of(&ann, &chat, "待办").await, place_of(&ann, &chat, "相册").await);
    let path = format!("/chats/{chat}");
    let desk = json!([{"id": album, "size": "large"}, {"id": todo, "size": "icon"}]);
    ann.patch(&path, json!({"desk": desk})).await;
    ann.until("her layout", |s| (s.prefs.get(&chat)?["desk"] == desk).then_some(())).await;
    let phone = ann.world.sign_in("boss", 1).await;
    phone.until("it on another device", |s| (s.prefs.get(&chat)?["desk"] == desk).then_some(())).await;
    assert!(bob.state().prefs[&chat]["desk"].is_null());
    ann.refused("PATCH", &path, json!({"desk": [{"id": todo, "size": "huge"}]}), 422).await;
    ann.refused("PATCH", &path, json!({"desk": vec![json!({"id": todo, "size": "icon"}); 101]}), 422).await;
}

#[tokio::test]
async fn a_component_is_shared_updated_and_converted() {
    let (ann, bob, chat) = two().await;
    ann.refused("POST", "/components", json!({"fan": 1, "manifest": component(1, "what")["manifest"], "html": "<iframe>"}), 422).await;
    let id = ann.post("/components", component(1, "what")).await["id"].as_str().unwrap().to_owned();
    let place = ann.post(&format!("/chats/{chat}/components"), json!({"component_id": id})).await["id"].as_str().unwrap().to_owned();
    let row = bob.until_chat(&chat, "the component", |c| c.placements.get(&place).cloned()).await;
    // The page runs apart from fan, whoever opens it.
    let page = reqwest::get(format!("{}/component/{}", ann.world.url(1), row["hash"].as_str().unwrap())).await.unwrap();
    let csp = page.headers()["content-security-policy"].to_str().unwrap().to_owned();
    assert!(csp.starts_with("sandbox allow-scripts;") && csp.contains("connect-src 'none'"), "{csp}");
    write(&bob, &place, json!([{"collection": "rows", "id": "a", "fields": {"what": "晚饭"}}])).await;

    // Shown as a card, twice asked but sent once. It carries the component and nothing of what is in it.
    for _ in 0..2 {
        ann.post(&format!("/components/{id}/share"), json!({"client_id": "card", "chats": [chat]})).await;
    }
    let cards = bob
        .until_chat(&chat, "the card", |c| {
            Some(c.messages.values().filter(|m| m["parts"][0]["type"] == "component").cloned().collect::<Vec<_>>())
                .filter(|l| !l.is_empty())
        })
        .await;
    assert!(cards.len() == 1 && cards[0]["parts"][0]["id"] == id && !cards[0].to_string().contains("晚饭"), "{cards:?}");

    // Bob takes it along and puts it elsewhere: another set of contents.
    bob.call("PUT", &format!("/components/{id}/keep"), json!({"from": ann.id()})).await;
    assert_eq!(bob.get("/components").await["items"][0]["name"], "记账");
    let copy = bob.post(&format!("/components/{id}/copy"), json!({})).await["id"].as_str().unwrap().to_owned();
    assert_eq!(bob.get(&format!("/components/{copy}")).await["origin_author_id"], ann.id());

    // A version with another form: nothing happens without converted contents, and going back brings the old ones.
    let hash: String = sqlx::query_scalar("INSERT INTO bundles SELECT 'v2', jsonb_set(replace(manifest::text, '\"what\"', '\"name\"')::jsonb, '{format}', '2'), html, 0 FROM bundles WHERE hash = $1 RETURNING hash")
        .bind(row["hash"].as_str().unwrap()).fetch_one(&ann.world.db).await.unwrap();
    sqlx::query("INSERT INTO component_versions VALUES ($1, 2, $2, 0)").bind(&id).bind(&hash).execute(&ann.world.db).await.unwrap();
    let path = format!("/placements/{place}");
    assert_eq!(ann.refused("PATCH", &path, json!({"version": 2}), 409).await, "needs_conversion");
    ann.patch(&path, json!({"version": 2, "converted": [{"collection": "rows", "id": "a", "body": {"name": "晚饭", "junk": 1}}]})).await;
    assert_eq!(one(&bob, &place, "a").await.unwrap(), json!({"name": "晚饭"}));
    ann.patch(&path, json!({"version": 1})).await;
    assert_eq!(one(&bob, &place, "a").await.unwrap(), json!({"what": "晚饭"}));

    // A private component that was never placed in a shared chat is hidden until shared as a card, and stays hidden to others.
    let private_id = ann.post("/components", component(1, "what")).await["id"].as_str().unwrap().to_owned();
    let eve = ann.world.newcomer(&ann, "eve", 1).await;
    bob.refused("GET", &format!("/components/{private_id}"), Value::Null, 404).await;
    bob.refused("POST", &format!("/components/{private_id}/copy"), json!({}), 404).await;
    ann.post(&format!("/components/{private_id}/share"), json!({"client_id": "card-private", "chats": [chat]})).await;
    assert_eq!(bob.get(&format!("/components/{private_id}")).await["id"], private_id);
    // Who left the group has no card to look at any more.
    let gone_id = ann.post("/components", component(1, "what")).await["id"].as_str().unwrap().to_owned();
    let group = ann.post("/groups", json!({"title": "散伙", "users": [bob.id()], "bots": []})).await["id"].as_str().unwrap().to_owned();
    ann.post(&format!("/components/{gone_id}/share"), json!({"client_id": "card-gone", "chats": [group]})).await;
    assert_eq!(bob.get(&format!("/components/{gone_id}")).await["id"], gone_id);
    ann.delete(&format!("/groups/{group}/members/user/{}", bob.id())).await;
    bob.refused("GET", &format!("/components/{gone_id}"), Value::Null, 404).await;
    bob.call("PUT", &format!("/components/{private_id}/keep"), json!({"from": ann.id()})).await;
    eve.refused("GET", &format!("/components/{private_id}"), Value::Null, 404).await;
    // A card that was passed on together with other messages is as good as one by itself.
    let shared = |c: &fan_tests::Chat| {
        c.messages.values().find(|m| m["parts"][0]["id"] == private_id.as_str()).map(|m| m["id"].as_str().unwrap().to_owned())
    };
    let (card, said, to) =
        (bob.until_chat(&chat, "the card", shared).await, ann.say(&chat, "用这个").await, ann.chat_with(&eve.id()).await);
    ann.post("/messages/forward", json!({"client_id": "together", "messages": [card, said], "chats": [to]})).await;
    assert_eq!(eve.get(&format!("/components/{private_id}")).await["id"], private_id);
}

#[tokio::test]
async fn reminders_and_pictures() {
    let (ann, bob, chat) = two().await;
    let place = place_of(&ann, &chat, "待办").await;
    let soon = now() + 1500;
    write(&ann, &place, json!([{"collection": "tasks", "id": "a", "fields": {"title": "交水费", "remind": soon, "who": bob.id()}}])).await;
    let left = async || -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM items WHERE remind_at IS NOT NULL").fetch_one(&ann.world.db).await.unwrap()
    };
    assert_eq!(left().await, 1);
    let mut rounds = 0;
    while left().await > 0 {
        rounds += 1;
        assert!(rounds < 100, "the reminder never goes out");
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    let upload = format!("{}/api/files?chat_id={chat}&name=a.png", ann.world.url(0));
    let file: Value =
        ann.http.post(upload).header("content-type", "image/png").body(vec![1, 2, 3]).send().await.unwrap().json().await.unwrap();
    let id = file["id"].as_str().unwrap();
    bob.refused("GET", &format!("/files/{id}"), json!({}), 404).await;
    let album = place_of(&ann, &chat, "相册").await;
    bob.refused("POST", &format!("/placements/{album}/items"), json!({"edits": [{"collection": "photos", "fields": {"image": id}}]}), 422)
        .await;
    write(&ann, &album, json!([{"collection": "photos", "fields": {"image": id}}])).await;
    assert_eq!(bob.http.get(format!("{}/api/files/{id}", bob.world.url(1))).send().await.unwrap().status(), 200);
}
