//! Tasks: who does them, who checks them, and that the state follows by itself.
use fan_protocol::RunState;
use fan_tests::{Chat, Computer, Page, Value, World, json};

async fn bot(owner: &Page, computer: &Computer, name: &str) -> String {
    let body = json!({"name": name, "shape": 1, "color": 2, "machine_id": computer.id, "harness": "mock", "permission": "edits"});
    owner.post("/bots", body).await["id"].as_str().unwrap().to_owned()
}
struct Todo<'a> {
    page: &'a Page,
    chat: String,
    place: String,
}
impl Todo<'_> {
    async fn write(&self, id: &str, fields: Value) {
        self.page
            .post(&format!("/placements/{}/items", self.place), json!({"edits": [{"collection": "tasks", "id": id, "fields": fields}]}))
            .await;
    }
    async fn refused(&self, id: &str, fields: Value) {
        self.page
            .refused(
                "POST",
                &format!("/placements/{}/items", self.place),
                json!({"edits": [{"collection": "tasks", "id": id, "fields": fields}]}),
                422,
            )
            .await;
    }
    async fn is(&self, id: &str, state: &str) -> Value {
        for _ in 0..100 {
            let items = self.page.get(&format!("/placements/{}/items", self.place)).await;
            let found = items["items"].as_array().unwrap().iter().find(|i| i["id"] == id).map(|i| i["body"].clone()).unwrap_or_default();
            if found["state"] == state {
                return found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("{id} never was {state}: {}", self.page.get(&format!("/placements/{}/items", self.place)).await)
    }
    async fn runs(&self, id: &str) -> usize {
        self.page.get(&format!("/placements/{}/items/{id}/runs", self.place)).await["items"].as_array().unwrap().len()
    }
}
async fn group<'a>(page: &'a Page, users: &[String], bots: &[&String]) -> Todo<'a> {
    let chat = page.post("/groups", json!({"title": "项目", "users": users, "bots": bots})).await["id"].as_str().unwrap().to_owned();
    let place = page
        .until_chat(&chat, "the group", |c: &Chat| {
            (c.slots.len() == bots.len()).then(|| c.placed("待办").unwrap()["id"].as_str().unwrap().to_owned())
        })
        .await;
    Todo { page, chat, place }
}

#[tokio::test]
async fn a_task_goes_to_a_bot_is_checked_and_comes_back() {
    let world = World::start().await;
    let boss = world.boss().await;
    let anna = world.newcomer(&boss, "anna", 1).await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (lead, writer, checker) = (bot(&boss, &pc, "负责人").await, bot(&boss, &pc, "写手").await, bot(&boss, &pc, "检查员").await);
    let todo = group(&boss, &[], &[&lead, &writer, &checker]).await;

    // Nobody checks: the Bot is done, so is the task. The Bot was told what it is about.
    todo.write("a", json!({"title": "改登录页", "note": "手机上也要好看", "who": writer})).await;
    pc.nothing_for(&writer).await;
    todo.write("a", json!({"state": "doing"})).await;
    let order = pc.answer(&writer, "改好了").await;
    assert!(order.text().contains("【任务】改登录页") && order.text().contains("手机上也要好看"), "{}", order.text());
    let a = todo.is("a", "done").await;
    assert!(a["result"] == "改好了" && a["done_at"].is_i64() && todo.runs("a").await == 1);

    // A Bot checks it, twice in vain; then a person has to look.
    todo.refused("b", json!({"title": "x", "who": writer, "reviewer": writer})).await;
    todo.write("b", json!({"title": "加搜索", "who": writer, "reviewer": checker, "checks": ["能搜中文", "很快"], "state": "doing"})).await;
    for round in 1..=3 {
        let (run, order) = pc.work_for(&writer).await;
        assert_eq!(order.text().contains("搜不到中文"), round > 1, "{}", order.text());
        let own = pc.tool(&order, "panel_write", json!({"component": "待办", "edits": [{"id": "b", "fields": {"state": "done"}}]})).await;
        assert!(own.is_err(), "who made it says that it is good");
        pc.accept(&run, 0);
        pc.say(&run, 0, "加好了");
        pc.end(&run, RunState::Done);
        todo.is("b", "review").await;
        let (run, order) = pc.work_for(&checker).await;
        assert!(
            order.text().contains("要验收的任务") && order.text().contains("1. 能搜中文") && order.text().contains("加好了"),
            "{}",
            order.text()
        );
        pc.tool(
            &order,
            "panel_write",
            json!({"component": "待办", "edits": [{"id": "b", "fields": {"state": "doing", "reason": "搜不到中文"}}]}),
        )
        .await
        .unwrap();
        pc.accept(&run, 0);
        pc.say(&run, 0, "没通过");
        pc.end(&run, RunState::Done);
    }
    let b = todo.is("b", "review").await;
    assert!(b["returns"] == 3 && b["trouble"].as_str().unwrap().contains("仍未通过"), "{b}");
    pc.nothing_for(&writer).await;
    todo.write("b", json!({"state": "done"})).await;
    assert!(todo.is("b", "done").await["trouble"].is_null());

    // It fails, and another one goes on with it.
    todo.write("c", json!({"title": "写文档", "who": writer, "state": "doing"})).await;
    let (run, _) = pc.work_for(&writer).await;
    pc.accept(&run, 0);
    pc.report(&run, RunState::Failed, |r| r.reason = Some("quota".into()));
    boss.until_chat(&todo.chat, "the end", |c| (c.states(&writer).last()? == "failed").then_some(())).await;
    assert_eq!(todo.is("c", "doing").await["trouble"], "额度已用完");
    todo.write("c", json!({"who": checker})).await;
    assert!(pc.answer(&checker, "写完了").await.text().contains("之前出的问题：额度已用完"));
    todo.is("c", "done").await;

    // People: only who has to check it says that it is good.
    let ours = group(&boss, &[anna.id()], &[]).await;
    anna.until_chat(&ours.chat, "the group", |_| Some(())).await;
    ours.write("d", json!({"title": "买菜", "who": boss.id(), "reviewer": anna.id()})).await;
    ours.refused("d", json!({"state": "done"})).await;
    ours.write("d", json!({"state": "review"})).await;
    Todo { page: &anna, chat: ours.chat.clone(), place: ours.place.clone() }.write("d", json!({"state": "done"})).await;
    ours.is("d", "done").await;
}

#[tokio::test]
async fn a_coordinator_gives_tasks_to_others() {
    let world = World::start().await;
    let boss = world.boss().await;
    let pc = Computer::plug_in(&boss, 1).await;
    let (lead, writer) = (bot(&boss, &pc, "负责人").await, bot(&boss, &pc, "写手").await);
    let todo = group(&boss, &[], &[&lead, &writer]).await;
    boss.patch(&format!("/groups/{}", todo.chat), json!({"coordinator_id": lead})).await;
    todo.write("big", json!({"title": "做一个网站", "who": lead, "state": "doing"})).await;
    let (run, order) = pc.work_for(&lead).await;
    pc.tool(
        &order,
        "panel_write",
        json!({"component": "待办", "edits": [{"id": "part", "fields": {"title": "写首页", "who": "写手", "state": "doing"}}]}),
    )
    .await
    .unwrap();
    pc.accept(&run, 0);
    pc.say(&run, 0, "分好了");
    pc.end(&run, RunState::Done);
    // Its own task goes on while the other works.
    assert!(pc.answer(&writer, "首页好了").await.text().contains("【任务】写首页"));
    todo.is("part", "done").await;
    todo.is("big", "doing").await;
    pc.answer(&lead, "都好了").await;
    assert_eq!(todo.is("big", "done").await["result"], "都好了");
}
