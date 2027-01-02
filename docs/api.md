# fan 接口文档（集成汇总）

由各模块分支 `docs/api.md` 在集成时汇总而成，供网页与后续 APP 统一对照。主仓协同改动（`0010_together.sql`：转交、运行记录、群职责/上下文上限、共享仓库）见 `gateway/src/api/routes.rs`。

## 目录

- [记忆（`memory`，`0004_memory.sql`）](#memory)
- [能力库与能力包（`library`，`0005_library.sql`）](#library)
- [模型 API 与直连 Bot（`models`，`0006_models.sql`）](#models)
- [电脑端扩展与多账户（`machines`，`0007_machines.sql`）](#machines)
- [搜索、语音、表情、只读与统计（`chat`，`0008_chat.sql`）](#chat)
- [账号导出、注销、续期与推送（`account`，`0009_account.sql`）](#account)
- [组件市场（`market`，`0011_market.sql`）](#market)
- [M2 协作补全（`m2-collab`：G18 / G20 / G21 / B12）](#m2-collab)

---

<a id="memory"></a>
## 记忆（`memory`，`0004_memory.sql`，`0036_apart.sql`）


给网页和 APP 用的接口，按模块写。通用的约定：都在 `/api` 下，都要登录；看不到的东西一律 `404 not_found`；错误是 `{ "code", "message" }`，`message` 可以直接给用户看；时间是毫秒。

### 记忆（12-29 起按 Bot 分开）

每条记忆只属于一个 Bot，只有它和它的主人看得到。所有 Bot 共用的是 `me.wishes`（个人偏好），群里共用的是 `group.goal`（群简介），都是一段由人写的文字，Bot 只能提议。

#### 一条记忆

```json
{
  "id": "mem_…", "scope": "member", "place_id": "群的编号/Bot 的编号",
  "text": "登录页等接口完成后再改", "long": false, "always": false, "pending": false, "mutes": [],
  "by_kind": "bot", "by_id": "谁记的",
  "source": { "chat_id": "…", "message_id": "…", "seq": 12, "run_id": "…" },
  "created_at": 1766600000000, "updated_at": 1766600000000, "deleted": false
}
```

| 字段 | 说明 |
|---|---|
| `scope` `place_id` | `bot`：Bot 的编号，和主人私聊时用；`member`：`群/Bot`，只在这个群里用。`user`（自己的编号）和 `intro`（群的编号）只是 Bot 的提议，等确认后写进个人偏好或群简介。以前的 `chat`、`persona` 不再出现 |
| `text` `long` | 列表里最多给前 300 字，`long` 为真时要看全文请读单条 |
| `always` | 每一轮都带上 |
| `pending` | 等我确认的提议，只出现在 `overview` 里 |
| `source` | 有 `seq`：能跳到 `chat_id` 里的那条消息；有 `run_id`：Bot 在那次运行里记的；有 `import`：从程序以前的记忆导入的 |
| `mutes` | 不再使用，总是空的 |

#### 接口

| 接口 | 内容 | 返回 |
|---|---|---|
| `GET /memories/overview` | | `{ places: [{ scope, place_id, count, pending }], pending: [记忆] }` |
| `GET /memories` | `scope`、`place`、`find`（最多 200 字，按文字找）、`skip` | `{ items: [记忆], more }`，每次 50 条，始终带上的在前 |
| `GET /memories/{id}` | | 记忆，全文 |
| `POST /memories` | `scope`、`place`、`text`、`always`、`message_id`。`user`（不写 `place`）和 `intro`（只有群主）直接写进那段文字 | `{ id, known, masked }`，后两种的 `id` 是空的 |
| `PATCH /memories/{id}` | `text`、`always`，只写要改的 | `{ masked }` |
| `DELETE /memories/{id}` | | `{}`：Bot 不会再记下或提议同样的文字 |
| `POST /memories/{id}/confirm` | | `{}`：写进个人偏好（`user`）或群简介（`intro`，以及群主自己的 Bot 的 `member`），原来那条删掉 |
| `GET /runs/{id}/memories` | | `{ items: [记忆], saved: [记忆] }`：这次运行带了哪几条、保存了哪几条（01-01 起，替换了以前一条的带 `instead: true`；等待确认的提议不在里面），只有 Bot 的主人看得到，别人得到空的。`changed` 表示后来改过；已删的 `deleted` 为真，`text` 为空 |
| `GET /chats/{id}/about` | | `{ goal, unfinished }`：群简介和没做完的任务几个。`decisions` 等旧字段总是空的 |
| `PATCH /groups/{id}` | `goal`：群简介，最多 1000 字，只有群主能改 | |

- `known`：已经有一样的，没有新建。没收到回复时原样再发一次是安全的。
- `masked`：里面像密钥、令牌、私钥、密码的部分已经换成“[已遮住]”，原文没有保存。应当告诉用户。
- 新成员看到的简介：聊天里有一条事件 `added`（或建群的 `created`），`who` 里有自己，就在它下面显示 `about`。
- 运行记录（`GET /runs/{id}/record`）里带给 Bot 的记忆，别人看到时已经去掉。删除群时，各个 Bot 在这个群的记忆一起删掉。

| 状态 | `code` | 什么时候 |
|---|---|---|
| 400 | `empty` `too_long` | 没有文字；超过 8000 字 |
| 404 | `not_found` | 不存在，或不是自己的 |
| 409 | `known` | 改成了和另一条一样的内容 |
| 409 | `too_long` | 加上这条以后，个人偏好或群简介超过 1000 字 |
| 409 | `too_many` | 每人最多 5000 条；同一段文字最多 20 条提议在等 |
| 422 | `invalid` | 范围不对 |

#### 同步里多了什么

| 哪里 | 字段 |
|---|---|
| 用户 | `memory: { rev, pending, bots: { "Bot" 或 "群/Bot": 几条 } }`。没变时为 `null` |
| 用户的 `me` | `call_name`（称呼，最多 30 字）、`wishes`（个人偏好，最多 1000 字），用 `PATCH /me` 改，只在自己的同步里 |
| 聊天、往上翻页 | `uses: [{ run_id, count, saved }]`：这次运行带了几条记忆、保存了几条 |
| 聊天的 `memory` | 总是 `null` |

#### Bot 用的工具

| 工具 | 参数 | 说明 |
|---|---|---|
| `memory_list` | `skip` | 这里能用的，新的在前，每次 50 条 |
| `memory_search` | `query` | 按内容找，最多 20 条 |
| `memory_save` | `text`；`about`：`bot`（默认）、`user`、`intro`；`replaces`（编号） | `bot` 直接生效，记在当前的私聊或群里；`user` 只在和主人私聊时、`intro` 只在群里，都是提议。主人删过的同样文字得到 `forgotten` |
| `memory_delete` | `id` | 收回一条 |

留言助手的对话里没有这些工具。

#### Bot 查看聊天记录（12-31）

| 工具 | 参数 | 说明 |
|---|---|---|
| `chat_read` | `id`、`skip`；`query`；`before`、`limit` | 只看它所在的这个聊天。写 `id`（消息的 `seq`）看一条的全文，一次最多 4 万字，`skip` 接着看；写 `query` 按内容找；都不写就从最近的往前，默认 20 条，最多 50。返回 `{ messages: [{ id, from, at, text, more? }], earlier }`。发起人或 Bot 的主人自己看不到的消息（`hidden_before_seq` 之前）也不给；撤回的不给 |

#### Bot 查文件、额度、其他聊天和新建话题（01-02）

| 工具 | 参数 | 说明 |
|---|---|---|
| `file_list` | `query`、`before`、`limit` | 这个聊天里发过的文件，新的在前，默认 20 个，最多 50。返回 `{ files: [{ id, name, bytes, message, from, at }], earlier }`。看得到的范围和 `chat_read` 相同 |
| `file_read` | `id`、`skip` | 文件里的文字，一次最多 4 万字：PDF、`docx`、`pptx`、`xlsx`、`xls`、`ods`、文本（UTF-8、UTF-16、GB18030）和已转成文字的语音。最大 20 MB；图片、扫描件、有密码的和旧的 `doc`、`ppt` 读不了，会说明原因。文件在单独的进程里打开，它拿不到密钥和数据库地址，最多 40 秒 |
| `quota_read` | 无 | 私聊里是发起人自己的各个 Bot；群里是这个群的 Bot，而且只有主人打开“允许群成员查看额度”的才有数字（群里只有一个人时不用打开）。共用一个账户的写在一起，不写账户名称 |
| `chat_search` | `query`、`before`；或 `chat`、`id` | 在发起人看得到的所有聊天里找，每次 30 条；写结果里的 `chat` 和 `id`，返回那条的全文和前后各 5 条。只有和主人私聊时能用，群里和好友分享的电脑上一律 `403 private_only` |
| `topic_create` | `title`、`note` | 在和同一个 Bot 的私聊里新建话题并马上开始。新话题的第一条以发起人的名义发出，带一张写明来自该 Bot 的交接卡片；原来的聊天留一条系统消息 `{ event: "note", text, topic }`，`topic` 是新话题的编号。一次回复最多 3 个，这样建的话题里不能再建；群里是 `409 direct_only` |

#### Bot 提议、主人确认（01-02）

都只在和主人私聊时能用，群里和好友分享的电脑上一律 `403 private_only`。调用只留下一张等确认的卡片，一次回复最多 5 张，同一件事以最后一次为准。

| 工具 | 参数 | 确认以后 |
|---|---|---|
| `message_propose` | `to`（群名称、好友的名字或聊天编号）、`text`、`messages`（这个聊天里的消息编号） | 以主人的名义发到那个聊天；有 `messages` 时一起转发，和自己转发一样 |
| `group_propose` | `title`、`people`、`bots`（都写名字） | 创建群聊，只能是主人的好友和主人的 Bot |
| `bot_propose` | `bot`、`name`、`persona`、`model`、`effort`、`account` | 修改这个 Bot，下一次回复起生效。只写 `bot` 时不提议，返回现在的设置和可以选的模型、推理强度、账户 |

聊天的同步里多了 `offers`：`[{ id, run_id, bot_id, kind, what, state }]`，`kind` 是 `message`、`group` 或 `bot`，`state` 和 `proposals` 相同。转交仍在 `proposals` 里。

| 接口 | 请求 | 返回 |
|---|---|---|
| `POST /proposals/{id}/accept` | `{ what }`：确认前改过的内容，没改就写 `{}`。`message` 能改 `text`；`group` 能改 `title`、`users`、`bots`；`bot` 能改其余各项，写 `null` 是这一项不改 | `{ chat_id }`：发到的聊天或新建的群，`bot` 是 `null`。聊天里留一条系统消息 `note`。做不成时返回原因，提议仍然等着；已经处理过的是 `409 decided` |
| `POST /proposals/{id}/ignore` | | `{}` |


#### 导入程序以前的记忆

只有电脑的主人能用。电脑上的 Harness 带 `remembered`：它自己记过几条；别人的同步里总是 0。

| 接口 | 内容 | 返回 |
|---|---|---|
| `GET /machines/{id}/harnesses/{harness}/memories` | | `{ projects: [{ id, name, directory, updated_at, count, fresh }], last }`：`directory` 为 `null` 的是所有项目通用；`fresh` 是还没有导入过的几条；`last` 是最近一次导入，没有时为 `null` |
| `POST` 同上 | `bot_id`、`projects`（编号） | `{ id }`。整理要几分钟，用下一个接口看进度 |
| `GET /memory-imports/{id}` | | `{ id, bot_id, state, note, created_at, read, saved: { user, persona, bot }, skipped: [{ to, text, why, back }] }` |
| `POST /memory-imports/{id}/back` | `n`：`skipped` 里的第几条，从 0 起 | `{}` |
| `DELETE /memory-imports/{id}` | | `{}`：撤销，这次存下的都删掉，读过的可以再导入 |

`state`：`working`、`done`、`failed`（原因在 `note`）、`undone`。`why`：`duplicate`、`outdated`、`trivial`、`secret`（不能加回，得到 `422 secret`）、`deleted`（以前删过）。`user` 存成等确认的提议，`persona` 存成 Bot 的记忆并始终带上。同一个程序正在导入时再开始得到 `409 busy`；已撤销或没完成时加回、撤销得到 `409 not_done`。

---

<a id="library"></a>
## 能力库与能力包（`library`，`0005_library.sql`）


给网页和 APP 用的接口，按模块写。通用的约定：都在 `/api` 下，都要登录；看不到的东西一律 `404 not_found`；错误是 `{ "code", "message" }`，`message` 可以直接给用户看；时间是毫秒。

### 能力库和能力包

规则全在网关里，页面和 APP 只负责显示。库里的东西只有主人自己看得到；别人只能看到一个 Bot 用的能力包叫什么。

#### 同步里多了什么

| 位置 | 字段 |
|---|---|
| `type: "user"` | `abilities: [能力]`、`packs: [能力包]`，和别的列表一样只发变过的；删掉的带 `removed: true` |
| `type: "user"` 的 `bots[]` | `pack_id`，空就是没有能力包 |
| `type: "chat"` 里 Bot 的资料 | `pack: { id, name }` 或 `null`，和 Bot 聊天的人都看得到 |
| 运行的部件，`kind: "step"` | `source: { kind, name, source }`：这一步用了哪个 skill、MCP 或应用，来自哪里。用的是 Harness 内置工具时没有这一项 |
| 运行的部件，`kind: "notice"` | 新的 `code: "ability"`：能力包里有一项这次用不了，`text` 写原因，其余照常工作 |
| 运行的部件，`kind: "notice"` | 新的 `code: "compacted"`：Harness 自己压缩了上下文。同一条先写正在进行，再改成结果 |

**能力**

```json
{ "id": "ab_…", "kind": "mcp", "name": "notes", "about": "一句说明", "license": "MIT", "source": "从哪台电脑或哪个 Bot 来",
  "only_for": null, "looks": false, "version": 2, "secrets": [{ "name": "API_TOKEN", "set": true }],
  "proposed_by": null, "why": "", "removed": false, "builtin": true }
```

| 字段 | 说明 |
|---|---|
| `kind` | `skill` 或 `mcp` |
| `only_for` | 正文里写死了某家才有的工具时，是那家的名称 |
| `looks` | 主人说这个 MCP 只查资料、不改东西：只能看的 Bot 也能用，不再问 |
| `version` | 现在用的版本 |
| `secrets` | 它需要的密钥，只说填了没有，**值永远不会发回来** |
| `proposed_by` `why` | 有值就是 Bot 提议的，主人收下之前谁都用不了 |
| `builtin` | 繁星自带，不能改 |

**能力包**

```json
{ "id": "pk_…", "name": "前端开发", "items": ["ab_…"], "removed": false }
```

能力包就是一组 Skill 和 MCP，多个 Bot 可以共用。它不改变 Bot 的操作权限（12-29 起，迁移 `0038_packs.sql`：原来“只能看”“都要问”的能力包，把限制写进用它的 Bot 的权限；自带的三个能力包取消）。

#### 能力

| 接口 | 参数 | 返回 |
|---|---|---|
| `POST /abilities` | `{ name, about, license, looks, body }`，只有 `body` 必填；MCP 还要 `name`，skill 的名称、说明、许可证取自 `SKILL.md` | `{ id }` |
| `GET /abilities/{id}?version=` | `version` 不写就是现在用的 | `{ version, versions: [{ version, created_at }], body }` |
| `PATCH /abilities/{id}` | `about`、`license`、`looks`、`body`（存成新版本）、`version`（改用这个版本），都可以不写 | `{}` |
| `DELETE /abilities/{id}` | | `{}`。能力包里也会去掉它，密钥立即删除 |
| `POST /abilities/{id}/accept` | | `{ id }`。库里有同名的就成为它的新版本，`id` 是那一个 |
| `PUT /abilities/{id}/secrets/{name}` | `{ value }`，`null` 是删除 | `{}` |

发送时的 `body` 三选一：

- `{ "text": "SKILL.md 的全文" }`
- `{ "files": [{ "path": "SKILL.md", "data": "base64" }, …] }`，最多 300 个文件、2 MB
- `{ "launch": { "command", "args", "env" } }` 或 `{ "launch": { "url", "headers" } }`。要用密钥的地方写 `${名称}`

`GET` 返回的 `body`：skill 是 `{ files }`，MCP 直接是 `{ command, args, env }` 或 `{ url, headers }`。

- 同名的再加一次就是新版本；内容一样什么都不变，返回同一个 `id`。
- 收下 Bot 提议的 MCP 时，如果它盖过了已有的同名 MCP，**原来填的密钥会清掉**，要重新填：Bot 可能换了地址。

#### 能力包

| 接口 | 参数 | 返回 |
|---|---|---|
| `POST /packs` | `{ name, items }`，只有 `name` 必填 | `{ id }`。同名、内容也一样时返回已有的 |
| `PATCH /packs/{id}` | 和新建一样，**要写全**，没写的会变成空的 | `{}` |
| `POST /bots/{id}/abilities` | `{ ids }`，自己已有的能力 | `{ pack_id }`。放进这个 Bot 的能力包；没有就新建一个和 Bot 同名的 |
| `DELETE /packs/{id}` | | `{}` |
| `POST /bots`、`PATCH /bots/{id}` | 多了 `pack_id`，`null` 是没有能力包 | 不变 |

改了能力或能力包，用它的 Bot 从下一次运行起按新的来；正在运行的不变。

#### 电脑

| 接口 | 参数 | 返回 |
|---|---|---|
| `POST /machines/{id}/ask` | `{ "op": "library.scan" }` | `{ items: [{ id, kind, name, about, license, only_for, from, needs, wrong }] }` |
| `POST /machines/{id}/abilities` | `{ ids, unlicensed, bot_id?, pack_id? }`，`ids` 取自上面，最多 50 个；带 `bot_id` 或 `pack_id` 时同时放进那个能力包 | `{ ids: [能力的编号], pack_id }` |
| `GET /runs/{id}/skills/{name}` | 这次运行用到的电脑上的 Skill | `{ id, name, about, license, source, only_for, wrong, names: [文件], scripts, text }`，`scripts` 是脚本数量 |
| `POST /runs/{id}/skills/{name}` | `{ id, unlicensed, bot_id 或 pack_id }`，`id` 取自上面 | `{ ids, pack_id }` |
| `GET /machines/{id}/abilities` | | `{ missing: [{ id, reason, text }] }`：这台电脑还不能用的，`reason` 是 `secret` 或 `program` |

扫描只读不改。`from` 是哪几家程序里有它，`needs` 是要填的密钥名称，`wrong` 有值就不能导入。密钥的值不会离开电脑，添加后要另外填。Skill 的 `source` 写明来自哪个 GitHub 仓库和版本，查不到时写电脑名称。

`/runs/{id}/skills/…` 只有 Bot 的主人能用，而且那次运行真的用过这个 Skill，否则 404。

#### 实际有什么

| 接口 | 返回 |
|---|---|
| `GET /bots/{id}/inventory` | 见下 |
| `GET /runs/{id}/inventory` | `{ inventory }`，那一次运行时的 |

只有 Bot 的主人能看。`inventory` 是最近一次为主人工作时，Harness 自己报告的；还没有工作过就是 `null`。

```json
{
  "pack": { "id": "pk_…", "name": "前端开发" },
  "permission": "read",
  "problems": [{ "code": "missing", "kind": "mcp", "name": "notes", "text": "notes 用不了：缺少密钥 API_TOKEN" }],
  "at": 1766600000000, "harness": "…", "machine_id": "…",
  "inventory": {
    "items": [{ "kind": "mcp", "name": "notes", "source": "pack", "state": "missing", "note": "…", "tools": ["search"] }],
    "unread": ["plugin", "app"]
  }
}
```

| 字段 | 值 |
|---|---|
| `permission` | 实际生效的权限 |
| `problems[].code` | `own_servers` 只读拦不住 Harness 自己放行过的 MCP；`missing`、`failed`、`refused` 是某一项用不了 |
| `items[].kind` | `skill`、`mcp`、`plugin`、`app`、`tool` |
| `items[].source` | `pack` 能力包、`fan` 繁星、`account` 账号自带、`machine` 电脑自带、`builtin` 程序内置 |
| `items[].state` | `ready` 能用；`unknown` 交给它了，但它没说收没收；`missing` 缺密钥或程序；`failed` 没连上；`refused` 被限制挡住 |
| `unread` | Harness 没有报告的种类。显示“无法读取”，不能显示成没有 |

#### 给电脑用

`GET /machine/skills/{hash}`，用电脑凭据，返回 `{ files }`；只给得到这台电脑主人的 skill。密钥不走接口，只随工作单在连接里发，不存进工作单。

#### 错误

| code | 状态 | 什么时候 |
|---|---|---|
| `invalid` | 422 | 内容不对，`message` 写明哪里；密钥直接写在启动方式里也是它 |
| `not_found` | 404 | 没有，或者不是自己的；能力包里选了没收下的；改用没有的版本；填了它不需要的密钥 |
| `name_taken` | 409 | 能力包重名 |
| `in_use` | 409 | 还有 Bot 在用这个能力包 |
| `no_license` | 409 | 要导入的 skill 没有写许可证；用户确认后带 `unlicensed: true` 再发 |
| `changed` | 409 | 电脑上的内容在扫描之后变了，重新扫描 |
| `too_many` | 409 | 能力库满了，最多 500 个 |
| `machine_offline` `machine_silent` | 409、504 | 电脑离线；没有回应 |

重复发送：新建、导入、收下和改动重发都得到同样的结果，不会多出一份；重发删除得到 404，当作已经删掉。


---

<a id="models"></a>
## 模型 API 与直连 Bot（`models`，`0006_models.sql`）


本文按模块补充各公开接口，均位于 `/api` 下（除登录外均需登录 Cookie 或 `Authorization: Bearer`；Cookie 修改请求需同源 `Origin` 与 `X-Fan: 1`）。看不到的资源一律返回 `404`（`code: "not_found"`），不透露是否存在。

错误统一返回：

```json
{ "code": "bad_key", "message": "密钥不对，或已经失效", "detail": "可选原文" }
```

---

### 模型 API（`models`）

对应需求：P1–P4、A3、B1。密钥只进不出：写入数据库前用 `Vault`（AES-256-GCM，AAD 绑定 `api_id`）加密保存，永不写入日志、永不回传网页/APP，删除 API 时立即清空密文。

#### 同步新增字段

**`user` 范围新增 `apis: Api[]`**

- 自己的 API（`mine: true`）：
  ```json
  {
    "id": "api_…",
    "mine": true,
    "name": "测试服务",
    "protocol": "openai",
    "base_url": "https://api.example.com/v1",
    "enabled": true,
    "problem": "bad_key",
    "detail": "HTTP 401",
    "balance": { "left": 12.5, "unit": "CNY", "at": 1700000000000, "way": "/user/balance" },
    "balance_from": { "path": "/my/money", "field": "data.rest.0", "unit": "点" },
    "models": [{ "id": "gpt-4o", "name": "gpt-4o", "images": true, "tools": true, "context": 128000, "output": 16384 }],
    "chosen": ["gpt-4o"],
    "created_at": 1700000000000,
    "removed": false
  }
  ```
  - `chosen` 为 `null` 表示全部模型可用；`problem`、`detail`、`balance`、`balance_from` 为空时省略。
  - 永远不包含 `key`。

**`user` 范围的 `bots` 改动**
- 新增 `api_id: string | null`；`machine_id`、`harness` 改为可空（直连 API Bot 时两者均为 `null`）。

**`chat` 范围的 `bots`（`BotProfile`）新增字段**
- `computer: boolean`：是否运行在电脑上。
- `off: string | null`：当前不可用原因（`api_off`、`api_deleted`、`api_unfit`、`no_model`）；正常时为 `null`。
- 直连 API Bot 时 `online: true`，`harness` 返回虚拟项 `{ id: "api", name: "模型 API", permissions: ["read"], steer: false, ranges: true, models: [...] }`。

#### 接口列表

| 方法 | 路径 | 说明 |
|---|---|---|
| `POST` | `/api/apis/test` | 测试地址和密钥并读取模型列表（不落库） |
| `POST` | `/api/apis` | 添加模型 API（支持 `client_id` 幂等） |
| `GET` | `/api/apis/{id}` | 查看该 API 被多少 Bot 使用（仅主人） |
| `PATCH` | `/api/apis/{id}` | 修改配置或启停（仅主人） |
| `DELETE` | `/api/apis/{id}` | 删除 API，清空密钥，停止相关运行（仅主人） |
| `POST` | `/api/apis/{id}/refresh` | 重新探测并更新模型列表（仅主人） |
| `POST` | `/api/apis/{id}/balance` | 读取并保存余额（仅主人，带缓存与限流） |
| `GET` | `/api/usage?since=<ms>` | 按模型、Bot、用户统计 API 用量 |

##### `Draft`（测试/添加/修改共用的配置对象）

```json
{
  "name": "测试服务",
  "protocol": "openai",
  "base_url": "https://api.example.com/v1",
  "key": "sk-…",
  "typed": ["custom-model"],
  "chosen": ["gpt-4o"],
  "balance_from": { "path": "/my/money", "field": "data.rest.0", "unit": "点" },
  "client_id": "可选幂等键"
}
```

- `protocol`: `"openai"` 或 `"anthropic"`。
- `key`: 修改或测试已有 API 时可省略（沿用原密钥，但**仅限同一 origin**，换地址必须重填密钥，否则返回 `422 key_needed`）。
- `typed`: 最多 100 个，读不到模型列表时手填模型名（会发一次最短探测请求验证）。
- `chosen`: 最多 2000 个，只开放这些模型；`null` 或省略表示全部。
- `balance_from`: 可选自定义余额接口；`path` 必须以 `/` 开头且不能以 `//` 开头（同源），`field` 为点分 JSON 路径（如 `data.rest.0`），`unit` 最多 10 字。
- 地址安全：只允许 `http`/`https`，不允许用户名密码、query 或 fragment；拒绝内网/回环/保留地址（`FAN_API_HOSTS` 可显式放行测试或内网服务），禁止跟随重定向。

##### `POST /api/apis/test`
- 请求：`{ "id": "可选，修改已有 API 时传", "draft": Draft }`
- 返回：`{ "base_url": "规范化后的地址", "models": [Model], "open": false }`
  - `open: true` 表示模型列表无需密钥即可访问，密钥是否有效将在实际调用时确认。
- 限流：每用户 10 分钟最多 40 次探测（与添加/修改/刷新共用）。

##### `POST /api/apis`
- 请求：`Draft`
- 返回：`{ "id": "api_…" }`
- 幂等：同一个用户携带相同 `client_id` 重复或并发发送，只创建一条并返回同一 `id`。
- 模型列表和 `typed` 均为空时返回 `409 no_list`。

##### `GET /api/apis/{id}`
- 仅主人可访问（否则 `404`）。
- 返回：`{ "bots": 3, "of_others": 0, "users": [] }`（供删除前提示影响范围；后两项固定为空，留给旧版安卓）。

##### `PATCH /api/apis/{id}`
- 请求：`{ "draft": Draft?, "enabled": boolean? }`（至少一项，否则 `422 invalid`）
- 返回：`{}`
- 并发保护：事务内锁住主人，检查 `keyed_at` 未被并发修改，否则 `409 changed_meanwhile`。
- `enabled: false` 时立即停止所有正在使用该 API 的运行，新消息排队等待。
- 仅改 `name`、`chosen`、`balance_from` 时不重新探测外部服务。

##### `DELETE /api/apis/{id}`
- 仅主人可访问。
- 停止所有相关运行；清空 `key`、`models`、`chosen`、`balance_from`、`balance`、`problem`、`detail`，保留 `id`/`name` 供历史用量显示。相关 Bot 不删除，状态显示 `api_deleted`。
- 返回：`{}`

##### `POST /api/apis/{id}/refresh`
- 仅主人可访问；重新调用模型列表。
- 若返回 `bad_key`，同步记录到 `apis.problem`。
- 返回：`{ "models": 4, "open": false }`

##### `POST /api/apis/{id}/balance`
- 请求：`{ "now": false }`
- 若未停用且距上次读取超过 60 秒（`now: true` 时为 2 秒），读取余额并写入同步。
- 自动尝试顺序：`/user/balance`（DeepSeek）、`/v1/usage`、`/v1/dashboard/billing/subscription`、`/api/v1/credits`（若上次成功过则优先试上次方式）；若配置了 `balance_from` 则只读自定义接口。
- 限流：每个 API 10 分钟最多 20 次。
- 返回：`{}`（结果通过 `user` 范围同步的 `apis[].balance` 下发）。

##### `GET /api/usage?since=<ms>`
- `since` 默认为 `0`（毫秒时间戳）。
- 返回：
  ```json
  {
    "rows": [
      {
        "api_id": "api_…",
        "api": "测试服务",
        "mine": true,
        "model": "big",
        "user_id": "u_…",
        "bot_id": "b_…",
        "runs": 2,
        "unknown": 0,
        "input": 200,
        "output": 10,
        "cached": 180
      }
    ],
    "people": [{ "id": "u_…", "name": "…" }]
  }
  ```
- 隐私规则：使用自己的 Bot 时返回 `user_id`（发起人）和 `bot_id`；别人使用自己授权的 API 时，`user_id` 为对方用户，`bot_id` 为 `null`（不透露对方用了哪个 Bot 或替谁运行）。

#### Bot 创建与修改接口改动（`POST /api/bots`、`PATCH /api/bots/{id}`）

- `machine_id`、`harness` 改为可选，`api_id` 为新增可选字段：
  - **直连 API Bot**：不传 `machine_id`/`harness`，传 `api_id` 与 `model`；`directory`、`effort` 被清空，`permission` 强制为 `"read"`。
  - **电脑 Bot + 自有 API**：同时传 `machine_id`、`harness`、`api_id`、`model`；仅允许主人自己的 API（密钥会随运行下发到该电脑），且该 Harness 必须声明支持对应协议（`harness.apis`）。

#### 常见错误码

| HTTP | `code` | 含义 |
|---|---|---|
| 400 | `bad_name` | 名称为空 |
| 400 | `bad_model` | 模型不存在或未选择模型 |
| 404 | `not_found` | API/用户不存在，或无权访问（含非管理员调用授权接口） |
| 409 | `changed_meanwhile` | 编辑期间地址或密钥已在别处更改 |
| 409 | `bad_key` | 密钥不对或已失效 |
| 409 | `quota` | API 额度用完 |
| 409 | `rate_limited` | API 限流 |
| 409 | `api_unreachable` | 连不上地址 |
| 409 | `api_blocked` | 命中内网/回环/保留地址拦截 |
| 409 | `api_moved` | 地址发生重定向 |
| 409 | `no_model` | 没有这个模型 |
| 409 | `no_list` | 读不到模型列表且未手填 |
| 409 | `bad_address` | 地址格式不合法 |
| 409 | `api_refused` | 模型 API 拒绝请求 |
| 409 | `api_down` | 模型 API 服务异常 |
| 409 | `api_broken` | 回答中断或不完整 |
| 409 | `too_long` | 上下文太长 |
| 409 | `no_balance` | 未找到可用余额接口或字段 |
| 409 | `api_off` / `api_deleted` / `api_unfit` | API 停用、已删除或程序不支持 |
| 409 | `no_computer` | 对直连 API Bot 调用文件/改动/目录接口 |
| 409 | `secret_lost` | 服务器主密钥更换，需重填密钥 |
| 422 | `bad_key` | 密钥含非法字符或过长 |
| 422 | `key_needed` | 更换地址时未重新填写密钥 |
| 422 | `bad_balance` | 自定义余额路径或字段不合法 |


---

<a id="machines"></a>
## 电脑端扩展与多账户（`machines`，`0007_machines.sql`）


> 本文件只收录各模块新增/变更的公开接口，便于网页端和以后的 APP 直接对接。错误格式统一为：
> `{ "code": "<stable_code>", "message": "<中文说明>", "detail": "<可选原文>" }`。
> 所有 `/api/*` 接口除登录/注册/配对申请/健康检查外均需登录（Cookie 或 `Authorization: Bearer`），且请求需带 `X-Fan-Client`。看不到或不属于自己的资源一律返回 `404`。

### 电脑、多账户、Harness 与会话导入（machines）

对应需求：`H3`、`H6`–`H10`、`H12`–`H14`、`H17`。

#### 1. `POST /api/machines/{id}/ask`

仅电脑主人可调用。向在线电脑发起即时查询或设置操作。

- **请求体**
  ```json
  { "op": "harness.set", "args": { "harness": "mock", "hidden": true } }
  ```
- **允许的 `op`**
  - 快速（30s 超时）：
    - `fs.list` — `{ path?: string }` 浏览目录
    - `fs.mkdir` — `{ path: string, name: string }` 新建文件夹
  - 耐心（75s 超时）：
    - `harness.scan` — `{}` 重新扫描已安装的 Harness
    - `acp.find` — `{}` 返回 `{found: [{name, line}], own: [{id, name, line}]}`：电脑上有、还没添加的已知程序，和已添加的
    - `acp.try` — `{line, name?, id?}` 按启动命令试一次，不调用模型，返回一份 Harness；没有应答是 `failed`，找不到是 `not_found`
    - `acp.set` — `{line, name?, id?}` 添加，有 `id` 时修改，返回 `{id}`；`config.json` 里其他设置不变
    - `acp.remove` — `{id}` 移除。电脑端太旧时以上四个返回 409 `outdated`
    - `harness.set` — `{ harness: string, program?: string, hidden?: boolean }` 选择程序副本（必须是已发现副本之一）、隐藏/恢复 Harness（不卸载）
    - `harness.update` — `{ harness: string }` 调用官方命令后台更新 Harness，立即返回 `{}`；进度通过同步里的 `harness.updating` / `harness.update_note` 推送
    - `account.login` — `{ harness: string, account?: string }` 启动官方登录流程；不传 `account` 时新建隔离账户；只有一个登录的程序不新建，返回的 `account` 是空的。返回 `{ login, account, link, code, paste }`
    - `account.cancel` — `{ login: string }` 取消进行中的登录，返回 `{}`
    - `account.read` — `{ harness: string, account?: string }` 立即刷新某个账户的登录状态与额度，返回 `{}`
  - 其它 `op`（如 `host.update`、`account.code`、`account.remove`、`history.list`、`history.read`）由独立接口控制，走这里一律返回 `404`。
- **常见错误**
  - `404 not_found`：电脑不存在、不属于自己或 `op` 不允许
  - `409 machine_offline`：电脑离线
  - `409 busy`：Harness 正在运行，暂时不能更新
  - `422 invalid`：`args` 不是对象
  - `504` / 电脑端错误码：超时或电脑端返回错误（保留 `message` 与 `detail`）

#### 2. `POST /api/machines/{id}/update`

仅电脑主人可调用。触发电脑端程序（`fan-host`）自更新：有任务时等待空闲后重启替换，连不上网关自动退回旧版本。

- **请求体**：空对象 `{}`
- **返回**
  ```json
  { "started": true }
  ```
  `started: false` 表示那里的每个文件都与服务端分发的一致（或电脑上报的 `build` 为空）。进度通过同步里的 `machine.update` 推送。
- **错误**
  - `404 not_found`：电脑不存在或不属于自己
  - `409 machine_offline`：电脑离线
  - `503 not_packed`：服务端 `host_dist` 缺少该平台所需文件

#### 3. `POST /api/machines/{id}/logins/{login}/code`

仅电脑主人可调用。将提供方页面返回的验证码/回调地址交给正在等待的登录进程。密钥通过 `app.vault` 加密存入 `machine_asks`，取走后即丢弃，不以明文落库、不进日志。

- **请求体**
  ```json
  { "code": "<最长 4096 字符>" }
  ```
- **返回**：`{}`
- **错误**
  - `404 not_found`：电脑不属于自己，或 `login` 已结束/不存在
  - `409 machine_offline`：电脑离线
  - `422 invalid`：验证码为空、过长或含控制字符

#### 4. `DELETE /api/machines/{id}/harnesses/{harness}/accounts/{account}?to={target}`

仅电脑主人可调用。移除一个多账户登录。若仍有 Bot 使用该账户，必须通过查询参数 `to` 指定要迁移到的目标账户 ID（`?to=` 空字符串表示电脑自己的默认登录）。

- **参数**
  - 路径：`id`（电脑 ID）、`harness`（Harness ID）、`account`（账户 ID，不能为空）
  - 查询：`to`（可选；有 Bot 使用该账户时必填；空值 `to=` 表示迁移到默认登录）
- **返回**：`{}`（重复删除已移除的账户同样返回 `200 {}`，幂等）
- **错误**
  - `400 invalid`：试图删除电脑自己的默认登录
  - `400 bad_account`：`to` 与被删账户相同，或该电脑上不存在目标账户
  - `404 not_found`：电脑或 Harness 不存在/不属于自己
  - `409 machine_offline`：电脑离线
  - `409 account_used`：有 Bot 在使用该账户且未提供 `to`（`message` 含数量）
  - `409 busy`：使用该账户的 Bot 正在运行

#### 5. `GET /api/machines/{id}/harnesses/{harness}/sessions`

仅电脑主人可调用。列出电脑上尚未导入任何聊天的已有会话。

- **查询参数**：`account`（可选）
- **返回**
  ```json
  {
    "sessions": [
      {
        "id": "<native_id>",
        "title": "旧对话一",
        "directory": "E:\\project",
        "updated_at": "2026-12-25T00:00:00Z",
        "refused": null,
        "foreign": false
      }
    ]
  }
  ```
  `refused` 非空表示该目录已不存在或属于受保护目录。`foreign`（可省略）为 `true` 表示这是同一家的桌面版里的会话：能读取，不能原样续接；它不针对文件夹时 `directory` 为空。只在读取电脑默认登录时列出。
- **错误**
  - `404 not_found`：电脑不属于自己或电脑上没有该 Harness
  - `409 machine_offline`：电脑离线

#### 6. `GET /api/machines/{id}/harnesses/{harness}/sessions/said`

仅电脑主人可调用。只读查看某段已有会话的对话内容（不调用模型）。

- **查询参数**
  - `id`（必填）：原会话 ID
  - `directory`（必填）：原会话目录
  - `foreign`（可选，默认 `false`）：列表里给的值
  - `account`（可选）
- **返回**
  ```json
  {
    "cut": false,
    "items": [
      { "who": "user", "text": "你好" },
      { "who": "bot", "text": "你好" }
    ]
  }
  ```
- **错误**
  - `404 not_found`：电脑不属于自己
  - `409 machine_offline`：电脑离线
  - 电脑端 `unreadable`：该 Harness 不支持读取历史内容（但同家仍可直接续接）

#### 7. `POST /api/chats/{id}/bots/{bot}/sessions/import`

仅 Bot 主人可调用，且仅限与该 Bot 的私聊（`direct`）、Bot 当前空闲。

- 同一家 Harness：直接绑定 `native_id` 与原目录续接；重复导入同一聊天返回同一个 `session_id`（幂等）；已被其他聊天导入则返回 `409 already_imported`。
- 不同家 Harness，或 `foreign` 为 `true`：读取原会话内容（从末尾最多保留 40,000 字），作为 `carry` 附加在第一条实际被模型接受的消息前面，不绑定 `native_id`。
- **请求体**
  ```json
  {
    "harness": "mock",
    "account": null,
    "id": "<native_id>",
    "directory": "E:\\project",
    "title": "旧对话一",
    "foreign": false,
    "topic": true
  }
  ```
- `topic`（可选，默认 `false`）：`true` 时成为该 Bot 的一个新话题，用 `title` 命名，原来的聊天不变。第一条是系统消息 `{ kind: "event", event: "imported", text }`，后面是以前说过的话（最近 200 段，已读，时间是导入的时间）；该程序不支持读取时只有系统消息；同一会话再次导入直接返回已有的话题。同家会话在原目录里继续，不另开分支。
- **返回**（`chat_id` 是它所在的聊天）
  ```json
  { "id": "s_...", "chat_id": "c0_..." }
  ```
- **错误**
  - `404 not_found`：聊天或 Bot 不存在/无权操作
  - `409 direct_only`：不是与 Bot 的私聊
  - `409 busy`：Bot 正在工作或仍有待处理消息
  - `409 already_imported`：同家会话已在别的聊天中导入
  - `409 nothing_said`：跨家导入时会话没有可带入的内容

#### 8. Bot 与安装接口变更

- `POST /api/bots`：新增可选字段 `account?: string | null`（`null`/空字符串表示电脑默认登录）。若所选 Harness 已被隐藏返回 `409 harness_hidden`；账户不存在返回 `400 bad_account`。
- `PATCH /api/bots/{id}`：新增可选字段 `account?: string | null`（省略表示保持不变，`null` 表示改回默认登录）。更换电脑或 Harness 且未显式更改 `account` 时，自动清空为默认登录。
- `GET /install/{name}`：除 Windows 的 `fan-host.exe`、`fan-watch.exe` 外，同时允许下载 Linux 的 `fan-host`、`fan-watch`（以及 `package.json`、`package-lock.json`），用于跨平台自更新校验。

#### 9. 同步流（`POST /api/stream`）新增字段

- **`user` 范围 `machines[]`（仅主人可见）**
  - `update_available: boolean` — 服务端分发的构建与电脑上报 `build` 不同时为 `true`（`build` 本身不回传）
  - `update: { state: "fetching" | "waiting" | "failed", note: string } | null` — 电脑端自更新进度
  - `harnesses[]` 新增：
    - `hidden: boolean` — 是否在新建选择中隐藏
    - `programs: [{ path: string, version: string }]` — 已发现的所有程序副本
    - `program: string | null` — 当前选用副本路径
    - `models[].group: string` — 模型属于哪家服务商，取自 ACP 选项的分组名；程序没有分组时不带此字段，聊天里的其他人看不到
    - `accounts: [{ id, name, state, note, link, quotas, quota_at }]` — 多账户列表；`id == ""` 为默认登录，`name` 已在电脑端脱敏；`quotas[]` 为 `{ group, models, minutes, left, resets_at }`；读不到额度时保留上次数值与 `quota_at`
    - `login: boolean` — 是否支持网页登录
    - `many: boolean` — 是否支持多账户
    - `updates: boolean`、`updating: boolean`、`update_note: string` — Harness 自更新能力与状态
    - `history: boolean` — 是否支持列出已有会话
- **`user` 范围 `bots[]`**：新增 `account: string | null`。
- **`chat` 范围 `bots[]`（群成员可见的 Bot 档案）**：`harness` 字段经过 `Harness::for_others()` 过滤，清空 `accounts`、`programs`、`program`、`hidden`、`login`、`many`、`updates`、`updating`、`update_note`、`history`、`note`，不向他人泄露主人的账户、路径或程序信息。
- **`chat` 范围 `slots[]`**：新增 `session_title: string | null`（导入的会话原标题）。
- **WebSocket 协议（`fan-protocol`）**：
  - `ToGateway::Hello` 新增 `build: String`、`update: Option<Update>`
  - `ToGateway::Harnesses` 新增 `update: Option<Update>`
  - `Spec` 新增 `account: Option<String>`


---

<a id="chat"></a>
## 搜索、语音、表情、只读与统计（`chat`，`0008_chat.sql`）


本文件记录 chat 分支新增和改动的接口、同步字段和错误码。所有路径均在 `/api` 下，除注明外均需登录；用 Cookie 登录时检查 `Origin` 和 `X-Fan: 1` 请求头，用 Bearer 的不需要；每个请求带 `X-Fan-Client: web/1.0`，版本太旧返回 `client_outdated`。

### 通用：请求编号 `X-Request-Id`

- 客户端可在任意 `/api/*` 请求上发送 `X-Request-Id`（8–64 位，仅允许 ASCII 字母、数字、`-`、`_`）；未传或不合法时网关生成 `q_...`。
- 网关在响应头回传最终的 `X-Request-Id`，写入网关日志（不记消息正文、搜索词或文件内容），并沿 `inbox.trace`、`runs.trace`、`machine_asks.trace` 传到电脑端（`ToHost::Run.trace`、`ToHost::Ask.trace`）。

### 搜索

#### `POST /api/search`

搜索词放在请求体而不是 URL，避免进入访问日志。

- **请求体**：
  ```json
  {
    "text": "登录 页",
    "kind": "messages",
    "chat_id": "c_...",
    "before": "1766634184000.m_..."
  }
  ```
  - `text`：必填，最多 200 字，按空白切分，最多取前 8 个词，全部命中且大小写不敏感。
  - `kind`：可选，默认 `"messages"`；支持 `"messages"`、`"files"`、`"names"`。
  - `chat_id`：可选，仅限 `messages` 和 `files`，限定在某个聊天内。
  - `topics`：可选，`true` 时连同 `chat_id` 下面的全部话题一起搜索。
  - `before`：可选，上一页返回的 `next` 游标（仅 `messages` / `files`）。
- **返回（`kind: "messages"`）**：每页最多 30 条，按时间倒序。
  ```json
  {
    "items": [
      {
        "id": "m_...",
        "chat_id": "c_...",
        "seq": 42,
        "sender_kind": "user",
        "sender_id": "u_...",
        "created_at": 1766634184000,
        "text": "…登录页 改好了…"
      }
    ],
    "next": "1766634184000.m_..."
  }
  ```
  - 搜索范围：`parts` 中 `kind` 为 `"text"` 的文字，以及语音 `file` 部件若已带有的 `text` 转写字段。
  - 只搜自己当前可见的聊天（未清空、未退出、`seq > hidden_before_seq`、未撤回、非系统消息）；管理员用这个接口同样搜不到别人的聊天，后台另有接口。
- **返回（`kind: "files"`）**：每页最多 30 条，按消息时间倒序、文件 `id` 倒序（游标格式 `<created_at>.<file_id>`）。语音消息（`seconds` 非空）和未发出或已撤回的附件不会出现。
  ```json
  {
    "items": [
      {
        "id": "f_...",
        "name": "登录流程.pdf",
        "mime": "application/pdf",
        "size": 12345,
        "chat_id": "c_...",
        "seq": 42,
        "sender_kind": "user",
        "sender_id": "u_...",
        "created_at": 1766634184000
      }
    ],
    "next": "1766634184000.f_..."
  }
  ```
- **返回（`kind: "names"`）**：最多 50 条，按最近聊天顺序排列。搜索自己列表中的群、好友、私聊对象和自己的 Bot（支持备注名、显示名、用户名）。
  ```json
  {
    "items": [
      { "kind": "group", "id": "c_...", "chat_id": "c_...", "name": "登录页改版" },
      { "kind": "user", "id": "u_...", "chat_id": "c_...", "name": "老周", "username": "bob" },
      { "kind": "bot", "id": "b_...", "chat_id": "c_...", "name": "助手", "username": null }
    ]
  }
  ```
  - `text` 空白时返回 `{ "items": [] }`（无 `next`）。
- **错误**：`422 invalid`（`text` 超过 200 字）。

### 语音消息

#### `POST /api/files`（新增查询参数 `seconds`）

- **查询参数**：`chat_id`、`name`、`width`、`height`、新增 `seconds`（整数，录音秒数）。
- **规则**：
  - 仅当 `Content-Type`（去掉 `;...` 参数后）为 `audio/mp4`、`audio/webm`、`audio/ogg`、`audio/mpeg`、`audio/wav` 时才记录 `seconds`，其余文件忽略该参数并返回 `seconds: null`。
  - 音频 MIME 存入去掉参数后的值；普通文件上限仍为 20 MB。
  - 发给 Bot 时作为 `[语音 <N> 秒]` 文本连同附件一起交付。
- **同步 / 返回字段改动**：`FilePart` 新增可选字段 `seconds?: number` 和 `text?: string`（转出的文字，转过才有）。
- **错误**：
  - `400 invalid`：`seconds < 1`（"语音长度不对"）
  - `400 voice_too_long`：`seconds > 300`（"语音最长 5 分钟"）

#### `POST /api/files/{id}/text`

把一条语音转成文字。能看到这条语音的人都可以要；转一次就留着，聊天里所有人都看到，也能搜到，转发时跟着走。

- **返回**：`{ "text": "帮我看看登录页" }`。同一条再要一次直接返回留着的文字。
- 发给有 Bot 的聊天时，网关在发出前自动转（最多等 25 秒）；转不出来也照常发送，Bot 仍收到录音。人和人之间不会自动转。
- 每人每天最多 300 条。费用算在管理员设的转写服务上，不计入 `GET /usage`（接口不报用量）。
- **错误**：`404 not_found`（看不到）、`400 invalid`（不是语音）、`409 no_speech`（管理员没有设置）、`409 nothing_said`（没听出内容）、`429 too_many_attempts`，以及模型 API 的错误（`bad_key`、`quota`、`api_unreachable`、`no_model` 等，都是 409）。

#### `POST /api/speech`

说话代替打字：请求体就是录音（`Content-Type` 同上面五种音频，最大 20 MB），返回文字，录音不保存。页面拿到文字后按普通文字消息发送。

- **返回**：`{ "text": "帮我看看登录页" }`。与语音转文字共用每人每天 300 条的上限。
- **错误**：`400 invalid`（不是音频）、`413 file_too_large`、`409 no_speech`、`409 nothing_said`、`429 too_many_attempts`，以及模型 API 的错误。

#### `PUT /api/settings/speech`（管理员）

全站共用的转写服务，由管理员直接填写，不属于任何人的模型 API，也不出现在模型 API 列表里。

- **请求体**：`{ "service": { "base_url": "https://api.siliconflow.cn/v1", "key": "...", "model": "FunAudioLLM/SenseVoiceSmall" } }`；`service` 为 `null` 表示关闭，同时删除密钥。`key` 省略表示不改，换了主机必须重填；空字符串表示不需要密钥。
- 网关先用一秒静音向它的 `audio/transcriptions` 试一次，不通过就不保存。**返回** `{ "unsure": null }`；服务能连上但拒绝静音录音时照常保存，`unsure` 是它的原话。
- **错误**：不是管理员返回 `404 not_found`；`400 bad_model`、`422 key_needed`、`422 bad_key`，以及试用时的 `409`（`bad_key`、`no_model`、`quota`、`api_unreachable`、`api_blocked`、`bad_address` 等）。
- `GET /api/server` 返回里的 `speech` 是当前的设置，`key` 只说明有没有密钥，不含密钥本身；同步流 `ready` 事件的 `speech: boolean` 表示现在能不能转，页面据此决定显不显示“转成文字”。

### 表情回应

#### `POST /api/messages/{id}/reactions`

对消息添加或移除自己的表情回应。表情回应属于原消息，**不产生新消息、不改变 `last_seq` 和未读数、不触发 Bot**。

- **请求体**：`{ "emoji": "👍", "on": true }`
- **返回**：`{}`。重复添加或重复取消幂等。
- **规则**：
  - 同一条消息最多 20 种不同表情（已存在的表情继续多人点击不受限制）。
  - 必须对消息可见且当前有权在该聊天发言（群成员或未拉黑的好友）。
  - 撤回消息时会一并清空该消息的表情回应。
- **同步字段改动**：`Message` 新增可选字段 `reactions?: Array<{ emoji: string; users: string[] }>`（按该表情首次出现时间排序，用户按点击时间排序）；更新时提升该消息的 `rev`。
- **错误**：
  - `404 not_found`：消息不存在、不可见、已撤回或为系统消息
  - `403`：无权在该聊天发言（如被拉黑、已删好友）
  - `422 invalid`：非表情文字、含空白/控制字符、纯 ASCII 或超过 12 个字符（"只能用表情回应"）
  - `400 too_many`：超过 20 种不同表情（"这条消息的表情太多了"）

### 表情包（收藏的图片）

#### `GET /api/stickers`

- **返回**：`{ "items": [{ "id": "k_...", "width": 100, "height": 80 }] }`（按收藏时间倒序）。

#### `POST /api/stickers`

- **请求体**：`{ "file_id": "f_..." }`
- **返回**：`{}`。同一用户按图片 `sha256` 去重（重复收藏只更新时间）。与消息附件共享同一份文件内容，原消息撤回后表情仍保留。
- **错误**：`404 not_found`（附件不可读）、`400 bad_image`（非支持的图片格式或超过 5 MB）、`400 too_many`（超过 300 个）。

#### `GET /api/stickers/{id}`

- **返回**：图片原始字节流，`Cache-Control: private, max-age=86400`。只能读取自己的收藏，否则 `404`。

#### `DELETE /api/stickers/{id}`

- **返回**：`{}`。仅删除收藏记录，已发出的消息附件不受影响；无引用时回收底层文件。

#### `POST /api/stickers/{id}/use`

将收藏的表情作为一条未发送的聊天附件放入指定聊天，随后用 `POST /api/chats/{chat_id}/messages` 发送。

- **请求体**：`{ "chat_id": "c_..." }`
- **返回**：`FilePart`（`{ kind: "file", id, name, mime, size, width, height, seconds: null }`）。
- **错误**：`404 not_found`（聊天不可见或表情不存在/不属于自己）。

### 插件桌面和额度

放哪些插件大家一样（`placements`），怎么摆各人自己定，跟着账号走。

- `PATCH /api/chats/{id}` 新增 `desk: [{id, size}]`：按先后排，`size` 是 `icon`（1×1）、`small`（2×2）、`wide`（4×2）、`large`（4×4）。最多 100 项。保存后在 `prefs[].desk` 里；没有写进来的插件排在最后。`PUT /api/chats/{id}/components`（给所有人排序）取消。
- `placements[]` 新增 `card: bool`：有没有小卡片。小卡片写在插件的 `manifest.card`，由页面照着内容画，不运行插件的代码；写法见 `gateway/components/guide.md`。
- `c_about`、`c_files` 不再是插件，旧聊天里的由 `0016_desk.sql` 移除。
- `GET /api/chats/{id}/bots/{bot}/quota` 返回 `{shown, quotas, quota_at, balance}`。主人总能看；别人要主人打开开关，否则 `shown` 为 `false`，其余为空。不返回账户名和密钥。用管理员授权的 API 时没有余额，因为那是别人的。
- 开关 `show_quota`：分享电脑时在 `PUT /api/machines/{id}/shares/{user}` 里（不写就保持原样），群里在 `PATCH /api/chats/{id}/bots/{bot}` 里，只有 Bot 的主人能改。Bot 在好友的电脑上时，两处都要电脑的主人先允许。

### 分享电脑和留言助手（`0021_share_computers.sql`）

分享的是电脑，不是 Bot。`/api/bots/{id}/shares/{user}` 和 `DELETE /api/contacts/bot/{id}` 已删除，`PATCH /api/contacts/bot/{id}`（给 Bot 写备注）12-29 也已删除，同步里的 `shares` 恒为空，只为没刷新的旧页面留着。

#### `PUT /api/machines/{id}/shares/{user}`

- **请求体**：`{ "harnesses": ["claude"], "level": "workspace" | "folders" | "commands", "folders": [{ "path": "D:\\docs", "write": false }], "show_quota": false }`。第一次分享会在私聊里发一张 `type: "machine"` 的卡片；再次调用是修改。
- **错误**：`404 not_found`（不是自己的电脑）、`403 not_friends`、`400 no_harness`（电脑上没有这个程序）、`409 no_ranges`（程序不能限制文件，只能用 `commands`）、`422 invalid`。

#### `DELETE /api/machines/{id}/shares/{user}`

收回。对方在这台电脑上的 Bot 立即停止，聊天和文件保留。删除好友、拉黑、删除电脑、停用账号时自动收回。

#### 对方的 Bot

- `POST /api/bots`、`PATCH /api/bots/{id}` 的 `machine_id` 可以是分享来的电脑，这时 `directory`、`account` 不保存，`api_id` 报 `api_unfit`。Bot 带 `lent: true`。
- 收回以后 `bots[].off` 是 `not_shared`；程序不再符合范围时是 `no_ranges`。换一个 `machine_id` 或 `api_id` 就能继续。

#### 好友的 Bot 进群

`GET /api/friends/{id}/bots` 返回 `{ bots: [{ id, name, shape, color, online, joinable }] }`，只有可以拉进主人也在的群的。不是好友时 `404`。

#### 留言助手（`0039_assistant.sql`）

取代每个 Bot 的临时聊天；`bots.guests` 和 `GET /api/bots/{id}/guests` 不再使用。

- `GET /api/me/assistant` 返回 `{ enabled, bot_id, friends, status, able }`。`friends` 为空是全部好友；`able` 是能当助手的 Bot（在自己的电脑或模型 API 上，程序能限制文件范围）。
- `PUT /api/me/assistant` 传 `{ enabled, bot_id, friends, status }`。Bot 不能用时 `409 not_able`；近况最多 200 个字。
- `GET /api/contacts/user/{id}` 多 `assistant: { bot_id, name, shape, color } | null`：好友能不能找到我的助手。
- `POST /api/bots/{id}/visit` 返回 `{ chat_id }`，已有的就返回原来那个。聊天带 `guest_until`：最后一次打开后保留 30 天，然后清空。
- 对话里不能建话题、不能发文件（`409 text_only`）、不能用工具。`409 guest_full`（24 小时内 30 条）、`403 not_shared`（已停用或不对这位好友开放）、`409 guest_over`（已结束）。
- 好友停下 10 分钟后，主人和这个 Bot 的“留言”话题里出现一条消息，第一段是 `{ kind: "letter", user_id, name, chat_id, from, to, count, begin, end, lines }`，`lines` 是好友的原话（最多 2000 字）。Bot 在线时随后加上一段文字：`内容：…`，需要答复时另有 `待答复：…`。电脑离线或整理失败时只有原话。
- `GET /api/letters/{message}`（主人）返回 `{ messages: [{ friend, text, at }] }`；原对话清空后是空的。

#### 同步字段

| 作用域 | 新增 |
|---|---|
| 用户 | `machine_shares: [{ machine_id, user_id, harnesses, level, folders, show_quota, revoked }]`：我分享出去的 |
| 用户 | `shared_machines: [{ id, owner_id, name, platform, protocol, online, harnesses, level, show_quota, revoked }]`：好友分享给我的；没有账户、目录和版本 |
| 用户的 `bots[]` | `lent` |
| 聊天 | `guest_until` |

### 置顶聊天排序

#### `PUT /api/chats/pinned`

保存当前用户的置顶聊天顺序。

- **请求体**：`{ "ids": ["c_2", "c_1"] }`（最多 500 个，否则 `422 invalid`）。
- **返回**：`{}`。仅更新属于当前用户且未删除（`NOT gone`）的聊天，将其设为 `pinned = true`，并按数组下标从 1 开始写入 `sort`。
- **同步字段改动**：`Pref` 新增字段 `sort: number | null`。通过 `PATCH /api/chats/{id}` 改动 `pinned` 会将 `sort` 清空（新置顶的排在最前）；改动 `muted`/`read_seq` 保留 `sort`。

### 等回复时的加载文案

#### `PUT /api/settings/lines`

- **权限**：仅管理员（非管理员返回 `404`）。
- **请求体**：`{ "lines": ["在路上", ""] }`（去首尾空白、过滤空行、每行最多 60 字、最多 500 行；传空数组恢复默认内置文案）。
- **返回**：`{}`。

#### `PUT /api/settings/motion`（12-29）

- **权限**：仅管理员（非管理员返回 `404`）。
- **请求体**：`{ "motion": "hop" }`，可选 `look`（张望）、`hop`（跳动，默认）、`sway`（摇摆）、`breathe`（呼吸）、`roll`（翻滚）、`any`（每次回复随机一种）；其他值返回 `422`。
- **返回**：`{}`。当前值在 `GET /api/server` 的 `motion`。

#### `PATCH /api/me`（个人文案）

- 新用户引导记在 `preferences.guide`：没有写时只对还没有 Bot 的人显示，`open` 进行中，`closed` 自己关闭，`done` 全部完成；`preferences.guide_past` 为 `true` 表示已导入过以前的内容。
- 12-29 起页面不再使用 `preferences.lines`：提示语只由管理员设，对所有人生效。

#### 同步流改动（`POST /api/stream`）

- `ready` 事件新增字段 `motion?: string`（12-29）：等待动作，取值见下。
- `ready` 事件新增字段 `lines?: string[]`，携带当前生效的全局默认加载文案；已打开的页面在下次重连时获取最新全局文案。

### 服务运行情况（统计）

#### `GET /api/server?days=1`

- **权限**：仅管理员（非管理员返回 `404`）。
- **参数**：`days` 可选，默认 1，限制在 `1..=30`。
- **返回**：仅统计数量与耗时分桶，不含任何消息正文或搜索词。
  ```json
  {
    "counts": {
      "requests": { "ok": 120, "refused": 3, "broken": 0 },
      "answers": { "50": 110, "100": 8 },
      "messages": { "50": 40, "300": 2 },
      "broken": { "GET /api/...": 1 }
    },
    "gateways": [{ "version": "1.0.0", "started_at": 1766634184000, "pages": 2,
      "load": { "host": "vps", "cpu": 12, "memory": [2100000000, 4100000000], "disk": [21000000000, 80000000000] } }],
    "speech": { "base_url": "https://api.siliconflow.cn/v1", "model": "FunAudioLLM/SenseVoiceSmall", "key": true },
    "people": 2,
    "machines": { "online": 1, "all": 1 },
    "runs": [{ "state": "failed", "reason": "quota", "count": 1 }],
    "lines": ["正在想", "让我想想"]
  }
  ```
- 耗时分桶键为毫秒上限：`50`、`100`、`300`、`1000`、`3000`、`10000`、`9223372036854775807`（更久）。
- `gateways[].load` 是网关所在机器的情况，每 10 秒更新：`cpu` 百分比，`memory`、`disk` 为 `[用了, 一共]`（字节）；读不到时为 `null`。
- 侧栏组件“服务器”（`c_server`，由页面或 APP 自己画）显示同一份内容。只有管理员能放（别人放返回 `404`），聊天里的其他人只看到“只有管理员能看”。
- `counts` 保留 30 天，`gateways` 保留 1 天并仅列出 1 分钟内活跃的网关。


---

<a id="account"></a>
## 账号导出、注销、续期与推送（`account`，`0009_account.sql`）


给网页和 APP（iOS / Android）共用的公开 HTTP 接口。所有路径均在 `/api` 下；错误统一为 `{ "code": "...", "message": "中文说明", "detail": "可选" }`。

APP 请求带 `X-Fan-Client: ios/1` 或 `X-Fan-Client: android/1` 和 `Authorization: Bearer <token>`（不走 Cookie，忽略附带的 Cookie）；网页走 `__Host-fan` Cookie + `X-Fan: 1` + 同源 `Origin`。

---

### 账号、设备、导出、注销与推送（account）

#### `GET /api/version`（无需登录，不受 `client_outdated` 限制）
返回网关版本、各类客户端最低兼容主版本、以及 APP 下载地址。
- 返回：`{ "version": "0.1.0", "oldest": { "web": 1, "ios": 1, "android": 1 }, "download": { "ios": "https://..." | null, "android": "https://..." | null }, "clients": { "windows": { "version", "size" } | null, "linux": 同左, "android": 同左 } }`
- `clients`：这个服务器能提供的安装包和字节数，下载页用。`linux`（12-31）在 `/install.sh` 要用的文件齐全时才有，字节数是 `fan-host` 的。没有设 `FAN_APP_ANDROID` 而服务器有安卓安装包时，`download.android` 是 `地址/install/android`。
- 其他 `/api/*` 接口（`/api/health` 除外）遇到低于 `oldest` 的客户端时返回 `426` `{ "code": "client_outdated", "message": "版本太旧，请更新 APP" | "版本太旧，请刷新页面" }`。

#### `POST /api/login` / `POST /api/join/{code}`（新增可选字段）
- 新增请求字段：`device?: string`（APP 可传入更准确的设备名，最多 30 字）。
- 网页登录响应：`{ "expires_at": <ms> }`（同时设置 `Set-Cookie: __Host-fan=...`）。
- APP 登录响应：`{ "token": "...", "expires_at": <ms> }`（不设置 Cookie）。

#### `POST /api/login/renew`
续期当前登录凭据，重置 90 天有效期。旧凭据在续期后 **10 分钟内**仍可识别，且期间用同一旧凭据重复续期会返回**同一个新凭据**（防响应丢失导致掉线）。
- 鉴权：当前凭据（Bearer 或 Cookie），无需额外请求体。
- 返回：同 `/api/login`（APP 为 `{ "token", "expires_at" }`，网页更新 Cookie 并返回 `{ "expires_at" }`）。
- 错误：`401 signed_out`（凭据为空、无效、已过期、或用户已停用/注销）。

#### `GET /api/me`
当前是谁登录。同一域名下的其他网站可以把收到的 Cookie 转来，用它确认登录和管理员身份。
- 返回：`{ "id", "username", "display_name", "role": "admin"|"user", "is_admin": bool }`；没有登录是 `401 signed_out`。

#### `GET /api/me/logins`
列出当前用户所有未过期的登录设备。
- 返回：`{ "items": [{ "id", "client": "web"|"ios"|"android", "device", "created_at", "last_seen_at", "expires_at", "current": bool }] }`

#### `PATCH /api/me/logins/{id}`
修改自己某个登录设备的显示名称。
- 参数：`{ "device": "1~30 字" }`
- 返回：`{}`
- 错误：`400 bad_name`；`404 not_found`（不存在或属于他人）。

#### `DELETE /api/me/logins/{id}`
退出指定登录设备（同时清理其推送登记，并立即断开该设备的实时同步流）。幂等。
- 返回：`{}`

#### `DELETE /api/me/logins`
退出除当前设备外的其他所有登录设备（同时清理它们的推送登记）。
- 返回：`{}`

#### `GET /api/me/export`
查询当前用户最近一次数据导出状态。
- 返回：无有效导出时 `{ "state": "none" }`；有导出时 `{ "state": "waiting" | "ready" | "failed", "size": <bytes|null>, "created_at": <ms>, "expires_at": <ms> }`。

#### `POST /api/me/export`
请求打包导出当前用户可见的全部数据，包括 Bot 每一步的输出和改动（后台异步生成 ZIP，3 天内有效，每人同时最多一份）。重复请求时若已有 `waiting` 任务则不重复创建；若为 `ready`/`failed` 则替换。
- 返回：当前导出状态（同 `GET /api/me/export`）。
- 错误：`429 too_many_attempts`（每人每天最多 5 次）。

#### `GET /api/me/export/file`
下载本人已就绪的导出 ZIP（固定路径，仅返回本人文件）。
- 响应：`application/zip`，`Content-Disposition: attachment; filename*=UTF-8''...`（`我的繁星数据.zip`），`Cache-Control: no-store`。
- 错误：`404 not_found`（无导出、未就绪或已过期）。

#### `POST /api/me/close`
注销当前账号：验证密码并确认不是唯一管理员后，断开并移除其电脑、撤回其在群里的 Bot、离开群聊、清理好友与私密聊天（仅本人或已注销对方可见的聊天正文/文件/运行/侧栏）、吊销未使用的邀请链接、删除待发推送/在线状态和导出文件；与他人共有的聊天保留并显示“已注销用户”。
- 参数：`{ "password": "当前密码" }`
- 返回：`{}`（同时清除网页 Cookie）。
- 错误：`400 wrong_password`；`409 last_admin`（唯一管理员）；`429 too_many_attempts`（密码校验限速）。

#### `GET /api/push` / `POST /api/push` / `DELETE /api/push`（推送分层）
- `GET /api/push` 新增返回字段 `kinds`：`{ "key": "<VAPID 公钥>", "kinds": { "web": true, "apple": bool, "huawei": bool, "xiaomi": bool } }`。
- `POST /api/push` 新增可选字段 `kind?: "web" | "apple" | "huawei" | "xiaomi"`（默认 `"web"`）。
  - `"web"`：校验 `endpoint` 必须在允许主机白名单内且带合法 `keys` (`p256dh`/`auth`)。
  - `"apple"` / `"huawei"` / `"xiaomi"`：服务端未配齐对应环境变量时返回 `409 push_off`；未知 `kind` 或格式非法返回 `400 bad_push`。
  - 同一登录设备新登记会替换该设备旧登记；同一 `endpoint` 重新登记会归属给新登录用户。

#### `POST /api/pairings/{code}`（新增可选字段）
- 新增请求字段：`machine_id?: string`。传入时表示“重装电脑后顶替自己已有的离线电脑”（保留该电脑上的 Bot 关联，旧凭据立即失效）。
- 错误：`404 not_found`（`machine_id` 不存在或不属于自己）；`404 bad_code`（配对码无效/过期）；`409 machine_online`（原电脑仍在线，此时配对码不作废）。
- `sign_in` 不再使用，传了也不起作用（12-27，改为先登录再添加）。

#### 扫码登录
- `POST /api/login/requests`，`{ device?: string }`，不用登录：要登录的设备取一个码。返回 `{ code, ticket, minutes: 5 }`。二维码的内容是 `地址/scan/{code}`，`ticket` 只留在这台设备上。
- `GET /api/login/requests/{code}`，要登录：`{ device, ip }`，让已登录的人看清是谁在请求。`POST` 同一地址表示同意，码随即作废。无效或过期 `404`。
- `POST /api/login/ticket`，`{ ticket }`：没人同意时返回 `{ "waiting": true }`；同意后返回同 `/api/login`，只能用一次。过期或已用过 `401 bad_ticket`。

#### Windows 客户端
- `GET /api/pairings/{code}` 不再返回 `signs_in`。
- `GET /api/pairings/{code}` 返回 `machine_id`：服务器认出它是我的哪台电脑，认不出为 `null`。认得出时 `POST` 不带 `machine_id` 也会沿用那一台。同步里的 `machines[]` 有 `known`：以后能不能自动认出。
- `GET /api/machines/client`：`{ windows: boolean }`，这个服务器有没有客户端安装包。新页面改用 `GET /api/version` 的 `clients`，这个留给旧页面。
- `GET /install/windows`：下载安装包，文件名是 `Fanstar-Setup@地址.exe`（端口的冒号写成下划线）。没有时 `404 not_packed`。
- `GET /install/android`：下载安卓安装包，不用登录。文件是 `FAN_HOST_DIST` 里的 `fanstar-版本.apk`，有几个时给版本最新的；没有时 `404 not_packed`。
- `GET /install/{name}` 另外允许 `fanstar.exe`、`WebView2Loader.dll`、`fan-server.exe`；服务器有这些文件时，已装客户端的电脑更新时一起换。
- 从服务器本机（`127.0.0.1`）下载安装包时，文件名里用 `FAN_ORIGINS` 的第一个 https 地址：这份安装包多半要给别的电脑用。

#### 首次设置和家用服务器（12-31）
- `GET /api/site`，不用登录：`{ address: string | null }`，别人打开繁星用的地址（`FAN_ORIGINS` 的第一个 https 地址）。网页在服务器本机打开时，邀请链接和二维码用它。
- `GET /api/setup`，不用登录：`{ open: boolean }`。网关带着 `FAN_SETUP_KEY`（至少 20 个字符）启动，而且还没有任何用户时为真。
- `POST /api/setup`，`{ key, username, display_name, password, device? }`：创建第一个管理员并登录，返回同 `/api/login`。`403 wrong_key`、`403 setup_closed`（已经有用户）。
- `GET /api/admin/server`，管理员：`{ kept: null | {...} }`。只有由 `fan-server` 看管的服务器才有内容：`name`、`version`、`newer`、`checked`、`address`、`tailscale: { installed, signed_in }`、`page`（要在浏览器里打开的 Tailscale 网页）、`autostart`、`awake`、`backup: { on, folder, last, failed, list: [{ name, at, size }] }`、`busy`、`failed: { what, why }`。
- `POST /api/admin/server`，管理员：`{ what }` 为 `autostart`、`awake`、`backup`（带 `on`），`folder`（带 `folder`），`back_up`，`restore`（带 `name`），`update`，`sign_in`，`open`。后五个立即返回，进展看 `busy`，结果看 `failed`；期间网关可能重启。没有看管程序时 `404`；不能做时 `400 keeper_refused`，没有响应时 `503 keeper_gone`。

#### 同步流变化
- `POST /api/stream` 的 `ready` 事件新增字段：`expires_at`（当前登录过期时间，毫秒）。
- 消息部件 `event` 新增类型：`"note"`（系统提示，展示 `part.text`）。


---

<a id="market"></a>
## 组件市场（`market`，`0011_market.sql`）


通用约定：除标明“公开”的接口外均需登录（Cookie 或 `Authorization: Bearer`），错误统一为 `{ "code": "...", "message": "...", "detail"?: "..." }`。

### 组件市场（X9 X10 X11 X12、V7）

繁星自带三个示例组件，开始就在市场里：`c_plan` 计划、`c_saved` 收藏、`c_notes` 笔记，作者显示为“繁星”，用法和别的组件完全一样。管理员可以下架，网关重启后不会自己回来。

从网址、GitHub 导入和读取外部索引，每人每 10 分钟最多 60 次，超过返回 `429 too_many_attempts`。

#### 1. 分类与浏览

- `GET /api/market/categories`（需登录）
  - 返回：`{ "items": [{ "id": "productivity", "name": "效率" }, ...] }`
- `GET /api/market`（需登录）
  - 参数：`category`、`q`（按名称和说明搜索，转义通配符）、`limit`（默认 20，最大 100）、`offset`（默认 0）；管理员可传 `include_unlisted=true`、`include_disabled=true`。
  - 返回：`{ "items": Listing[], "total": number, "limit": number, "offset": number, "categories": Category[] }`
  - `Listing` 字段：`component_id`、`version`、`latest_version`、`category`、`state`（`listed` | `unlisted`）、`summary`、`listed_at`、`updated_at`、`unlisted_at`、`name`、`icon`、`color`、`about`、`license`、`permissions`、`hosts`、`news`、`hash`、`author_id`、`author_name`、`origin_author`、`origin_source`、`disabled`、`disabled_reason`、`user_count`、`chat_count`、`in_library`、`installed_version`、`shots`（`[{ id, mime, size, url }]`）。
- `GET /api/market/listings/{id}`（需登录）
  - 返回单个 `Listing`。已下架或停用的条目仅作者、管理员、已在库或已在聊天中使用的人可见，否则 `404`。

#### 2. 发布与下架

- `POST /api/market/listings`（需登录，仅组件作者）
  - 请求体：`{ "component_id": string, "version"?: number, "category": string, "summary"?: string }`
  - 幂等：重复发布同组件会更新当前条目并重新上架。
  - 返回：`{ "component_id", "version", "category", "state": "listed" }`
  - 错误：`403 author_only`、`403 component_disabled`、`422 bad_category`、`404 not_found`
- `DELETE /api/market/listings/{id}`（需登录，作者或管理员，幂等）
  - 将条目设为 `unlisted`；已在用的聊天继续正常使用，并同步收到 `listed_state: "unlisted"`。
  - 错误：`403 author_only`、`404 not_found`

#### 3. 截图

- `POST /api/market/listings/{id}/shots`（需登录，仅作者）
  - 请求体：图片二进制流，`Content-Type` 为 `image/png`、`image/jpeg`、`image/gif`、`image/webp`、`image/avif`，服务端同时校验文件魔数。上限 5 MB，单组件最多 6 张。
  - 返回：`{ "id", "mime", "size", "url": "/api/market/shots/{id}" }`
  - 错误：`400 bad_image`、`400 file_empty`、`403 author_only`、`403 component_disabled`、`409 too_many_shots`、`413 file_too_large`
- `DELETE /api/market/listings/{id}/shots/{shot}`（需登录，作者或管理员）
- `GET /api/market/shots/{shot}`（需登录，按条目可见性校验）
  - 响应头带 `Content-Security-Policy: default-src 'none'; sandbox`。

#### 4. 收进我的组件与更新（X9、X10）

复用现有接口：

- `PUT /api/components/{id}/keep`
  - 请求体：`{ "version"?: number, "from"?: string, "confirm_permissions"?: boolean }`
  - 可见性：自带组件、自己的组件、市场上架组件、管理员、已在库或已在自己聊天里的组件；否则 `404`。
  - 停用组件返回 `403 component_disabled`。
  - 从已有版本更新到需要更多权限/域名的版本时，未传 `confirm_permissions: true` 返回 `409 permissions_changed`（`detail` 为 JSON：`{ "added_permissions": [...], "added_hosts": [...] }`）。
- `PATCH /api/placements/{id}`
  - 请求体新增可选字段 `"confirm_permissions"?: boolean`。
  - 按聊天分别确认更新；权限变多未确认时返回 `409 permissions_changed`；内容格式变化未转换返回 `409 needs_conversion`（失败保持旧版本）；组件停用时拒绝更新/恢复（`403 component_disabled`），仍允许 `removed: true`。
- `GET /api/components`（我的组件）
  - 每项新增：`origin_author`、`origin_source`、`license`、`disabled`、`disabled_reason`、`listed_state`、`unlisted_at`、`has_update`、`permissions_changed`、`added_permissions`、`added_hosts`。
  - `chats[i]` 新增：`latest`、`has_update`、`permissions_changed`、`added_permissions`、`added_hosts`。
- `GET /api/components/{id}`
  - 新增：`origin_author`、`origin_source`、`disabled`、`disabled_at`、`disabled_reason`、`listed_state`、`listed_version`、`listed_category`、`unlisted_at`。
- 同步流 `placements` 行新增字段：
  - `disabled`、`disabled_reason`、`listed_state`、`latest_version`、`has_update`。

#### 5. 导出、导入与市场索引（X11）

- `GET /api/components/{id}/export?version=<n>`（需登录，停用返回 `403 component_disabled`）
  - 返回下载附件 JSON：`{ "fan": 1, "origin": { "id", "author_id", "author_name", "source", "license", "version" }, "manifest", "html" }`
- `POST /api/components`（复用现有导入接口）
  - 接收上述导出 JSON，保留 `origin.author_name`、`origin.source` 与 `license`。
- `POST /api/market/import/url`（需登录）
  - 请求体：`{ "url": string }`（经安全抓取器获取，仅 HTTPS、拒绝内网/本机/保留 IP、跳转重验、限大小和超时）
  - 返回：`{ "id": string }`
- `POST /api/market/import/github`（需登录）
  - 请求体：`{ "url": "https://github.com/owner/repo", "ref"?: string, "path"?: string }`
  - 下载公开仓库 tar.gz（上限 4 MB，解压上限 8 MB，最多 100 文件，单文件 2 MB，拒绝路径穿越和链接/设备文件），读取 `manifest.json`、`index.html`（及可选 `LICENSE`），保留原作者与许可证。
  - 返回：`{ "id", "origin_author", "origin_source" }`
- `GET /api/market/index`（**公开**，无需登录）
  - 返回本站已上架且未停用组件的 JSON 索引：`{ "fan": 1, "name": "繁星组件市场", "updated_at", "items": [...] }`
- `GET /api/market/public/{id}`（**公开**，无需登录）
  - 返回已上架且未停用组件的导出 JSON；未上架或停用返回 `404`。
- `GET /api/market/indexes`（需登录）：列出已添加的外部市场索引。
- `POST /api/market/indexes`（仅管理员，非管理员 `404`）：`{ "url": string, "name"?: string }`，抓取并校验 `fan === 1` 后保存。重复返回 `409 duplicate_index`。
- `GET /api/market/indexes/{id}?category=&q=`（需登录）：实时安全抓取并过滤外部索引内容。
- `DELETE /api/market/indexes/{id}`（仅管理员，非管理员 `404`）。

#### 6. 停用、恢复与举报（X12、V7）

- `POST /api/market/components/{id}/disable`（仅管理员，非管理员 `404`）
  - 请求体：`{ "reason": string }`（必填，1–300 字）
  - 停用后所有地方停止运行（包括 `/component/{hash}`、读写内容、收进库、放进聊天、更新、分享、复制、导出、上架），内容保留，同步流即时通知所有受影响聊天。
- `DELETE /api/market/components/{id}/disable`（仅管理员，非管理员 `404`）
  - 恢复组件并通知所有受影响聊天。
- `POST /api/market/reports`（需登录，每人每 24 小时限 20 次）
  - 请求体：`{ "component_id": string, "reason": "malicious" | "privacy" | "spam" | "copyright" | "broken" | "other", "detail"?: string }`
  - 同一用户对同一组件已有 `open` 举报时返回 `409 already_reported`。
  - 返回：`{ "id": string }`
- `GET /api/market/reports?state=&limit=&offset=`（仅管理员，非管理员 `404`）
- `POST /api/market/reports/{id}/handle`（仅管理员，非管理员 `404`）
  - 请求体：`{ "action": "dismiss" | "unlist" | "disable", "note"?: string }`
  - 已处理过的返回 `409 already_handled`。

<a id="m2-collab"></a>
## M2 协作补全（`m2-collab`：G18 / G20 / G21 / B12）

本节不新增数据库迁移（复用 `chat_members`、`chat_bots`、`sessions`、`runs`、`presence`、`memories`、`groups` 与侧栏任务表）。

### G18：Bot 移出群聊后重新加入恢复设置

复用现有接口：`DELETE /api/groups/{id}/members/bot/{other}`、`POST /api/groups/{id}/members`、`PATCH /api/groups/{id}/members/bot/{other}`、`PATCH /api/chats/{id}/bots/{bot}`。

- 移出 Bot 时仅标记 `chat_members.left_at` 并停止运行，保留群内 `nickname`、`duty` 及 `chat_bots` 中的 `model`、`effort`、`permission`、`directory`、`context_limit`、`repo`。
- 重新加入时恢复上述设置并将 `paused` 置为 `false`、`seen_seq` 推进到当前 `last_seq`；若原 `nickname` 已被其他 Bot 占用则自动追加数字后缀。重复加入幂等。

### G20：群简介与新成员自动简介

- `GET /api/chats/{id}/brief`（需登录，仅群成员，私聊或非成员返回 `404`）
  - 返回结构化简介与可直接展示的摘要文案：
    - `chat_id`、`title`、`goal`、`repo`（共享仓库地址，若已设置）、`coordinator_id`
    - `members`：`[{ "kind": "user"|"bot", "id", "name", "role"|"nickname"|"display_name"|"duty"|"coordinator" }]`
    - `decisions`、`decisions_more`：不再使用，总是空的
    - `tasks`：`[{ "placement_id", "collection", "id", "title", "state", "who", "who_name", "reviewer", "reviewer_name", "due" }]`（最多 30 项 `doing`/`review`/`open` 任务）及 `unfinished`（未完成总数）
    - `summary`：整理好的简短群简介文本
  - 不包含任何消息正文，也不包含 Bot 的人设。
- **自动投递**：通过 `POST /api/groups/{id}/members` 实际新加入成员（人或 Bot，重复调用幂等不重发）时，自动写入一条系统事件 `{ "kind": "event", "event": "brief", "by", "who", "text", "brief" }`。新加入 Bot 的首次上下文 `role` 简报同时携带群简介与最多 10 项未完成任务（标题、状态、负责人）。

### G21：主人不在线时显示“等某某确认”及转交

- **同步流扩展（`runs` 行）**：当 `state == "waiting"` 时附加：
  - `decider_online`：`boolean`（依据 `presence` 心跳表实时计算）
  - `decider_name`：`string`
  - `waiting_hint`：`string`（仅当 `!decider_online` 时为 `"等<decider_name>确认"`）
- **在线状态切换即时推送**：`POST /api/presence` 仅在用户整体在线状态发生 `offline <-> online` 翻转时，推进该用户有 `waiting` 运行的聊天 `rev`，使在线客户端即时更新提示（常规心跳不额外写库）。
- `GET /api/chats/{id}/waiting`（需登录，仅聊天成员，否则 `404`）
  - 返回：`{ "items": [{ "run_id", "bot_id", "bot_name", "decider_id", "decider_name", "decider_online", "waiting_label": "等<name>确认", "can_transfer": boolean, "created_at" }] }`
  - `can_transfer`：群聊且存在其他 Bot，并且 `!decider_online || decider_id == 当前用户`。
- `POST /api/runs/{id}/transfer`（需登录，仅群成员，否则 `404`）
  - 请求体：`{ "to": string, "note"?: string, "messages"?: number, "client_id": string }`（`messages` 默认 20，`client_id` 必填用于幂等）
  - 行为：在群锁内**不联系离线主人的电脑**，直接将卡住的 `waiting` 运行结束为 `state = "stopped", reason = "transferred"`（之后原电脑重连上报会被网关回复 `Forget`），更新原回复消息并暂停原 Bot 的 `slot`，转移关联未完成任务到 `to`，发出带安全问题标题（不含路径/diff/detail）的 `handover` 卡片并投递给 `to`。
  - 返回：`{ "chat_id", "message_id", "run_id", "repeated": boolean }`（同一用户同一 `client_id` 重复请求返回 `200` 及 `repeated: true`）。
  - 错误：`404 not_found`、`409 group_only`、`409 not_waiting`、`409 owner_online`、`422 invalid`、`422 too_long`。

### B12：切换账户 / 电脑 / 目录时自动延续上下文

- 网关在 `sessions.place` 匹配中纳入 `account`（仅在有电脑且已指定账户时写入，兼容既有记录）；切换账户、电脑或工作目录任一项导致旧会话无法续接（`elsewhere`）时，自动创建新上下文（`native_id = null`）并写入系统事件 `renewed`（`text: "moved"`）。
- 新上下文复用 `sessions.carry_from` 与 `sessions.carry` 携带此前对话内容（最多 `60,000` 字，受群 `context_limit` 折半约束，与当前待答消息去重，优先保留最近连续尾段），且若旧会话有尚未被模型接收的导入 `carry` 文案也会无重复地迁入新上下文；聊天记录本身不变。

## 只有一种 Bot

- `POST /bots`、`PATCH /bots/{id}` 的 `persona`（最多 4000 字）是 Bot 唯一的一段人设，只有主人的同步里有。`duty` 不再接收，由网关写成人设的第一句（最多 60 字）。12-29 起只有主人的同步里有，别人看到的是空的。运行记录里的 `role` 只给主人。没有 `work`：以前的页面传来会被忽略。
- 同步里的 `runs`、`dues`、`slots` 增加 `goes_on`：这段上下文接着上一段。系统消息不再有 `renewed`。
- 群里没有 `@` 任何人时：`reply_to` 指向 Bot 的消息，就由它回答；否则两位以上用户的群里 Bot 不回答。
- 迁移 0014：`Pref` 和 `PATCH /api/chats/{id}` 不再有 `archived`。只有 Bot 能归档（`PATCH /bots/{id}` 的 `archived`），页面把它的私聊一起收起。

## 话题和分支

- `POST /api/chats/{id}/topics`，`{ message_id? }`，返回 `{ id }`。`{id}` 是和 Bot 的私聊或它的一个话题。不带 `message_id` 是空白话题，已有一个还没说过话的就返回那个；带上就是分支，这条和之前的内容作为新话题的上下文。错误：`409 direct_only`、`409 too_many`（最多 200 个）、`404`（消息不在这个聊天里、已撤回或已清空）。
- 同步里的聊天增加 `parent_id`：话题所属的聊天，其他聊天为 `null`。`title` 是话题名称，发出第一句之前为 `null`。分支的第一条是系统消息 `{ kind: "event", event: "branched", by, who: [], text }`，`text` 是来源话题的名称，来自原来的聊天时为空。
- `PATCH /api/chats/{id}` 增加 `title`：重命名话题，1 到 40 个字；和自己的 Bot 原来的那个聊天也可以，其他聊天返回 `409 topic_only`。
- `PATCH /api/chats/{id}` 的 `main` 和 `prefs[].main_id` 已停用（12-28）：没有主话题，最近有新消息的话题由页面算出。旧页面发来的 `main` 不起作用。
- 电脑的 `report` 增加 `title`：模型给这段对话概括的名字。话题没有名字，或名字取自第一句话时换上，只换一次；人改过的不动。和 Bot 最初的那个聊天也一样，它的 `title` 不再为空，推送里仍只写 Bot 的名字。
- 电脑的 `report` 增加 `model`：程序在这次运行里自己换用的模型，与所选的相同时不填。同步里的 `runs[]` 对应增加 `ran_on`，没有换过时不出现；`model` 仍是所选的模型。
- `DELETE /api/chats/{id}`：对话题是停止其中的工作并删除内容，不能恢复。原来的聊天在还有别的话题时也按话题删除：停止工作、清空、去掉名字、换新的上下文，插件、设置和置顶不变。其他聊天和以前一样。
- 插件（`placements`）和 `desk` 只在原来的聊天里。Bot 在话题里改了插件，`changes` 出现在这个话题里。在话题里 `POST /chats/{id}/components` 会放到原来的聊天。
- 私聊里用 `PATCH /chats/{id}/bots/{bot}` 改权限，对这个 Bot 的所有话题生效；模型、压缩和目录只改这一个话题（见下文）。
- `POST /api/search` 的 `names` 增加 `{ kind: "topic", id, chat_id, name, of }`，`of` 是 Bot 的名字。
- 迁移 0018：`chats` 增加 `parent_id`、`from_chat`、`from_seq`、`erased_at`。

## 电脑程序自动更新（12-28，迁移 0025）

- 开关是个人偏好 `auto_update`，对我的所有电脑生效，没有写就是开启：`PATCH /api/me` 的 `{ "preferences": { "auto_update": false } }` 关闭，`null` 恢复开启。
- 开启时网关自己发出 `host.update`，同一版只有一个网关会发。进度和手动更新一样，看 `machines[].update`。
- 新版启动不了、被恢复成原版本的，不再自动试同一版；下载失败过一小时再试，同一版最多三次。手动更新不受限制。
- `ToGateway::Hello` 新增 `files`：装在那里的各个文件的 SHA-256。`update_available` 按所有文件比较，只换了窗口程序也算新版。旧的电脑端不报，只比较 `build`。
- `machines` 增加 `files`、`update_tried`、`update_tries`、`update_next`，都不同步给页面。

## 操作权限对群成员同样适用（12-28，迁移 0026）

- `PATCH /api/chats/{id}/bots/{bot}` 新增 `for_members: bool`，只有 Bot 的主人能改，只在群里起作用。打开后，群成员发起的 Run 和主人发起的有同样的 `limits`；确认仍由主人做。
- 打开时如果这个群没有单独设过 `permission`，会把 Bot 当时的权限记到这个群里。
- 同步里的 `slots[]` 增加 `for_members`。

## 后台还在运行（12-31，迁移 0043）

- 电脑端新增消息 `ToGateway::Behind { tasks }`：现在全部留在后台运行的任务，每项 `session_id`、`id`、`name`、`ms`（已经多久，两台电脑的时钟不一样，所以不传时刻）。连上后发一次，有变化时再发；没列出的就是结束了。旧的服务器不认识，会忽略。
- 同步里的 `slots[]` 新增可选的 `behind`：`[{ "id", "name", "at" }]`，`at` 是按服务器时钟算的开始时刻。没有时是 `null`。电脑离线时保留原值，页面不显示。

## 群沙箱（12-31，迁移 0042）

- 电脑端报告的 `harnesses[]` 新增可选的 `rooms: true`：这个程序能在沙箱里运行。旧的电脑端没有这个字段，按不支持处理。
- 发给电脑端的 `Spec` 新增可选的 `room: true`：这次在沙箱里运行。主人和群成员各用一份会话。
- 运行失败的原因新增 `no_room`（这个程序不能给群成员用，主人没有打开开关）和 `room_failed`（沙箱没能启动，`detail` 里是原因）。

## 离线太久先问（12-28，迁移 0027）

- 同步里的 `dues` 新增可选的 `late: true`：电脑离线超过 1 小时，这条消息等发消息的人决定。
- `POST /api/chats/{id}/late` `{ go_on: bool }`：决定自己在这个聊天里所有 `late` 的消息。`true` 继续处理，`false` 不再处理。别人的不受影响。
- 对单条消息“立即发送”（`POST /api/messages/{id}/now`）也会去掉它的 `late`。

## Bot 发送的文件（12-28，迁移 0028）

- 附件（`kind: "file"`）新增可选的 `held: true`：文件在 Bot 的电脑上，服务器只转发。
- `GET /api/files/{id}`：
  - `?small=true`：图片的小预览（JPEG），电脑离线也有。没有小预览的照常取原件。
  - `?full=true`：只要原件，用于下载；电脑离线时 `409 machine_offline`。
  - 都不带：取原件；电脑离线而有小预览时给小预览（`Cache-Control: no-store`）。
- `POST /api/stickers` 不接受这样的图片（`400 bad_image`）。
- 电脑端：`GET /api/machine/sent` 返回要保留的编号；`ToHost::Ask` 新增 `sent.read` `{ held, from }`，返回 `{ size, data }`。工具的参数可以带 `x-send: true`，电脑端复制文件后只交出 `held`、`name`、`mime`、`size`、`sha256`、`width`、`height`、`preview`、`inside`。

## 每个话题的模型、自动压缩和命令（12-28，迁移 0031）

- `PATCH /api/chats/{id}/bots/{bot}`：私聊里 `model`、`effort`、`compact_at`、`directory`（12-31 起）只改这一个话题，`null` 表示跟着 Bot 的默认；`permission` 仍对所有话题生效。`slots[].session_model`、`session_effort` 不再参与决定用哪个模型。
- `compact_at`：50 到 95 的整数，或 `null`。`PATCH /api/bots/{id}` 设 Bot 的默认，`PATCH /api/groups/{id}/members/bot/{bot}` 由群主设群里的。依次取：聊天里的、Bot 的、95。同步里的 `slots[]` 和 `bots[]` 都有这个字段。群里旧的 `context_limit` 在选了 `compact_at` 之前仍有效，选后清除。
- 聊天里的系统消息新增 `event: "compacted"`（`by` 是用户表示手动，是 Bot 表示自动）和 `"compact_undone"`，只在私聊里。撤销用已有的 `PUT /api/chats/{id}/bots/{bot}/session`。
- `GET /api/chats/{id}/bots/{bot}/commands`：`{ items: [{ name, run, about, hint, skill }] }`。不是主人时为空列表。
- 电脑端：`inventory` 新增可选的 `commands`；`Input` 新增可选的 `command: true`，表示这句是命令，前面不能加任何内容。网关把命令存在 `bots.commands`，不同步给页面，换电脑或程序后清空。
- 主人发的以 `/` 开头、程序又确实有的，作为命令单独一次执行，不插进正在进行的回答。其他以 `/` 开头的，前面加上“消息原文：”，程序不会当命令执行。

## 任务卡片和后台任务（12-28，迁移 0032）

- 运行的部件新增 `kind: "plan"`：`items: [{ text, state }]`，`state` 是 `open`、`doing`、`done`。一次运行只有一个，原位更新。
- `kind: "step"` 新增可选字段：`at`（开始时间，毫秒，电脑的时钟）、`took`（用时，毫秒）、`pictures: [{ held, mime, width, height }]`（这一步看过的图片）。
- `GET /api/runs/{id}/steps/{pos}/pictures/{n}`：这张图片，从 Bot 的电脑转发，聊天里的人都能看。电脑离线时 `409 machine_offline`，30 天后不再保留。
- `tool: "background"` 的步骤：这次运行不是回答谁，而是答完后仍在运行的任务结束了，`title` 是任务名，`took` 是它用的时间。这样的运行不能重新生成（`409`）。
- 电脑端：`POST /api/machine/aloud`，用会话凭据，告诉网关 Harness 自己又开始说话；网关随后发来 `Input.background: true` 的工作单，电脑端不发送任何内容，只接着听。

## 自动压缩的数量（12-28，迁移 0033）

- `context_limit`：上下文用到多少 token 时压缩，至少 50000；`0` 是接近模型上限时（95%），`null` 表示跟着 Bot 的默认，Bot 也是 `null` 时等于 `0`。超过当前模型的上限时按 `0` 处理，设的数保留。
- `POST /api/bots`、`PATCH /api/bots/{id}`、`PATCH /api/chats/{id}/bots/{bot}`、`PATCH /api/groups/{id}/members/bot/{bot}` 都接受；同步里的 `bots[]`、聊天里 Bot 的资料和 `slots[]` 都有。小于 50000 时返回 `422`，不再自动改成 40000。
- 旧的 `compact_at`（百分比）仍可用，页面不再使用；设了 `context_limit` 就清除它。
- `slots[].context` 新增 `model`：这个用量和上限是哪个模型的。

### 程序自己压缩（01-01）

- Harness 新增 `shortens`：它会自己压缩，也能告诉它多少时压缩。选了数值或 `0`（接近上限）时，工作单带 `context_limit`，电脑端只对这一个进程设置，不改电脑上该程序自己的设置；都没有选时不带，由程序决定。这样的程序，网关只在接近模型上限，或告诉过它却超过 1.5 倍时才另开上下文。
- 其他程序不带 `context_limit`，仍由网关在下一条消息前压缩。
- 任务进行中压缩：运行的 `usage` 新增 `shortened`（次数）。聊天里不另外加消息，只写在任务卡片里：每次一个部件 `{ kind: "notice", code: "compacted", text, status, before, after }`。`status` 是 `running`、`done` 或 `failed`；`before`、`after` 是前后各用了多少 token，程序没说时没有。
- 空闲时压缩：电脑端 `POST /api/machine/shortened` `{ used, size }`，用会话凭据；网关更新用量，私聊里加一条 `compacted`，带 `before`、`after`，随后用 `context.read` 重新读一次并更正。同一个数说两次只算一次。手动压缩和网关另开上下文时没有这两个数。
- `compacted` 不算新消息：不计未读，也不改变聊天的顺序。

### 步骤和确认的完整内容（01-01）

- `kind: "step"` 新增可选字段：`about`（程序对这条命令的说明）、`command`（完整的命令，最多 2 万字节）、`cut`（哪些被截短：`command`、`output`、`diffs`）。截短的内容只保留开头，不再在正文里加说明文字，由页面写明。
- 聊天的同步里没有 `command`、`output`、`diffs`，有其中之一时 `more: true`，用 `GET /api/runs/{run}/steps/{pos}` 取。
- 等待确认的内容最多 2 万字节，超过时带 `cut: true`。

## 上下文里有什么（12-28）

- `GET /api/chats/{id}/bots/{bot}/context`：`{ used, size, parts: [{ kind, tokens, items? }], exact }`，仅主人。`parts` 加起来等于 `used`，从大到小。`kind` 有 `talk`、`results`、`files`、`tools`、`skills`、`notes`、`system`、`role`、`other`；`items` 是 `[{ name, tokens }]`。还没有上下文时 `409 nothing_yet`。
- `exact: true` 是程序自己给出的；`false` 是按聊天记录估算的分项，总数仍是程序给出的。
- 电脑端：`Ask` 新增 `context.read`，参数是最近一次运行的 `spec`。程序不提供时回 `not_told`，旧版电脑端回 `outdated`，网关都改用估算。

## 每台电脑各自的设置（12-28，迁移 0034）

- `PATCH /api/machines/{id}`：`name`、`auto_update`（是否自动更新）、`awake`（防止睡眠：`off`、`work`、`always`）都可以单独给，没给的不变。同步里的 `machines[]` 增加 `auto_update`、`awake` 和 `screen`（能否只关闭屏幕）。不同步给分享到这台电脑的好友。
- 个人偏好 `auto_update` 不再起作用；迁移时关闭过的，名下每台电脑都设为关闭。
- `POST /api/machines/{id}/ask` 的 `op` 新增 `screen.off`，仅主人：约 1.5 秒后关闭屏幕。
- 电脑端：`ToHost::You` 新增 `awake`，连接时和设置改变时各发一次，电脑端记在本机；`ToGateway::Hello` 新增 `screen`。旧的电脑端忽略 `awake`，也不报 `screen`。

## 个人简介（12-29，迁移 0035）

- `PATCH /api/me` 的 `about`：个人简介，最多 200 字，空的就是没有。同步里只有 `me.about`。
- `GET /api/contacts/user/{id}`：`{ "about" }`，只有好友能读，不是好友得到 404。不放进群聊的成员资料。

## 转发时的留言（12-29）

- `POST /api/messages/forward`、`POST /api/components/{id}/share` 新增可选的 `note`（最多 8000 字）：接在转发的内容后面，作为一条自己的消息，和它们同时送达。接收的 Bot 读完全部内容再开始，只回答一次。
- 转到还没有名字的话题时，话题按留言取名；没有留言按第一条有文字的内容取名。
- 不写 `note` 和以前一样；同一个 `client_id` 重复提交不会多发。

## 合并转发（12-31，迁移 0044）

- `POST /api/messages/forward` 的 `messages` 有两条或更多时，合成一条消息，只有一个部件：`{ "kind": "record", "title": "老周和开发助手的聊天记录", "items": [{ "from": { "name", "avatar"?, "bot"?: { "shape", "color" } }, "at", "parts": [...] }] }`。`from` 是原来聊天里大家看到的名字，不带编号；`parts` 里只有文字、文件和卡片，不会再有 `record`：转发的消息里有聊天记录时，摊开放进去。超过 200 条返回 400 `too_many`。
- 只有一条时和以前一样，照原样转发，聊天记录也是。新增可选的 `item`：`messages` 里只写那条聊天记录时，单独转发其中第几条（从 0 数起），没有这一条返回 400 `empty`。
- 引用一条聊天记录时，`quote.part` 的 `items` 是空的，只有标题。
- 里面的文件是新的一份，原消息撤回后仍能打开。不认识 `record` 的旧页面什么也不显示，刷新后正常。

## 意见反馈（12-29，迁移 0037）

- `POST /api/feedback`：`{ "client_id", "kind": "problem"|"idea", "text", "message_id"?, "version"? }`，返回 `{ "id" }`。同一个 `client_id` 重复提交只算一条。`text` 最多 4000 字；`message_id` 要是自己看得到的消息，否则 404；一天最多 30 条（429 `too_many`）。设备由服务器按请求识别。
- `PUT /api/feedback/{id}/pictures`：内容就是一张图片，最大 10 MB，每条反馈最多 6 张，只有提交的人能加。`GET /api/feedback/{id}/pictures/{n}`：从 0 数起，提交的人和管理员能看。
- `GET /api/feedback`：自己提交的，`{ "items": [{ "id", "kind", "text", "state": "open"|"done", "reply", "replied_at", "pictures": 1, "created_at" }] }`。
- 新的反馈通知所有管理员，回复或处理后通知提交的人。注销账户时，反馈和图片一起删除。

## 管理后台（12-29）

只有管理员能用，其他人一律 404。聊天、消息和运行只读；密码、密钥和登录凭证不在任何返回里。这些返回里的 `people` 和 `bots` 说明其中的编号是谁。

| 接口 | 内容 |
|---|---|
| `GET /api/admin/overview?from=` | `from` 是管理员所在时区今天零点的毫秒。在线用户、正在运行、排队、今日消息和失败、24 小时内同时运行的走势（`at_once.most`，48 段，每段取最多）、最近 8 次失败、电脑、数据库大小和连接、网关、请求耗时、未处理的反馈数 |
| `GET /api/admin/users` | 每个用户的最近在线、登录设备、邀请人，和 Bot、电脑、聊天、消息、运行、文件的数量。`database` 是按各人消息和运行的字节占比折算的，不是精确值 |
| `GET /api/admin/users/{id}/chats` | 这个用户的全部聊天，包括已离开的 |
| `POST /api/admin/users/{id}/search` | `{ "text", "before"? }`，在这个用户看得到的消息里搜索 |
| `GET /api/admin/chats/{id}/messages?before=` | 每页 50 条，附带对应的运行 |
| `GET /api/admin/runs?state=&user=&before=` | `state`：`active`、`failed` 或不填；每页 50 条 |
| `GET /api/admin/runs/{id}`、`…/steps/{pos}` | 一次运行的全部步骤、收到的内容和用量；某一步的完整输出 |
| `GET /api/admin/files/{id}` | 聊天里的文件，留在电脑上的由那台电脑传来 |
| `GET /api/admin/feedback?state=`、`GET`/`PATCH /api/admin/feedback/{id}` | 反馈列表、详情；`{ "reply"?, "done"? }` |

用户的新增、停用、删除和各项设置沿用原来的 `/api/users`、`/api/settings/*`。

## 话题的目录和分支树（12-31，迁移 0045）

- `GET /api/chats/{id}/bots/{bot}/tree`：只有 Bot 的主人能用（403 `owner_only`），由那台电脑回答。
  - 是 Git 仓库：`{ git: true, folder, repo, own, main: { on, commit, at, unsaved }, commits: [{ id, at, title }], branches: [分支], open: [{ name, at, of? }], merged: [{ name, at, of? }] }`。`own` 是这个话题自己的分支，直接在主目录里工作时为 `null`；`commits` 是主目录里有分支分出或合回的提交，新的在前；`open`、`merged` 是没有画出来的分支，未合并的和已合并的。
  - 分支：`{ name, head, at, files, ahead, unsaved, merged, from, into, of? }`。`from`、`into` 是从哪个提交分出、在哪个提交合回；`of` 是 `{ chat_id, bot_id, title, made }`，`made` 为 `true` 表示 Bot 自己用 Git 新建的。没有 `of` 的不知道是谁建的。本话题的总是画出，此外最多 8 个未合并、3 个已合并。
  - 不是：`{ git: false, folder, entries: [{ name, folder, git }], more }`，最多 100 项，`more` 是其余的数量。
  - 新增 `?inside=<目录里的相对路径，如 notes/2026>`：看里面的一个文件夹，回答和上面一样，另有 `inside`；是仓库时 `own` 不写。不能离开工作目录，找不到时 409 `not_found`。`GET …/changes`、`GET …/diff` 也能写 `inside`，只有主人能用；合并和放弃不能。
- `GET …/changes`、`GET …/diff` 新增 `?branch=`，`POST …/merge`、`POST …/discard` 新增 `branch`：看或处理同一仓库里的另一个分支，只有主人能用。不写时和以前一样。
- 错误（均为 409，除非另写）：`branch_gone` 分支已不在；`branch_unsaved` 分支里有未提交的改动，不能合并；`branch_in_use` 主目录正在使用这个分支；`busy` 这个分支所属的话题正在工作；`not_made_here` 不是 Bot 建的，不能放弃；`outdated` 电脑上的程序太旧。
- `PATCH /api/chats/{id}/bots/{bot}` 在私聊里改 `directory` 只改这一个话题，`null` 表示用 Bot 的默认目录。
- 发给电脑端的 `Spec` 新增可选的 `alone: true`：私聊，目录不是 Git 仓库时直接使用，不提醒。电脑的 `report` 新增可选的 `made: { repo, names }`：这次运行里 Bot 自己新建的分支。脚本里新建、命令和输出都没有写出名字的认不出来。
