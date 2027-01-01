# 怎么写一个侧栏插件

插件是聊天右边栏里的一个小应用：聊天里的人和 Bot 一起看、一起改同一份内容。它只有两个文件，没有后端，不用安装或编译任何东西：

- `manifest.json`：名称、图标、有哪些内容、每项有哪些字段、需要什么权限。
- `index.html`：页面。只写 `<style>`、`<div id="app"></div>` 和 `<script>`，不写 `<html>`、`<head>`、`<body>`。

读写内容、权限检查、历史、撤销、提醒、表单都由繁星完成，插件只管把内容画出来。

## 步骤

1. 新建一个文件夹，写好这两个文件。放在哪里，看 `component_preview` 的参数说明。
2. 调用 `component_preview`，写两个文件的路径。聊天里的人都会看到用假数据做的预览卡片并能点开看效果。改旧插件时把 `component` 写成它的名称。
3. 对方说哪里不对就改文件，再调用一次。预览里出错时，对方会把错误发给你。
4. 对方满意后由发起人自己点“添加到聊天”。你不能替他放。

## manifest.json

```json
{
  "name": "一起记账", "icon": "wallet", "color": 152, "about": "两个人一起记花了多少钱，看谁多付了。",
  "format": 1,
  "collections": {
    "rows": {
      "name": "账", "title": "what", "about": "一笔花销。pay 是付钱的人。",
      "fields": {
        "what": {"type": "text", "name": "花在哪里", "required": true},
        "money": {"type": "number", "name": "多少钱", "unit": "元", "required": true},
        "pay": {"type": "member", "name": "谁付的"},
        "day": {"type": "date", "name": "哪天"}
      }
    }
  },
  "summary": [{"collection": "rows", "text": "{n} 笔"}],
  "empty": "还没记账",
  "permissions": ["members"],
  "sample": {"rows": [{"what": "晚饭", "money": 128, "day": "2026-01-03"}, {"what": "电影票", "money": 90, "day": "2026-01-02"}]}
}
```

- `name` 不超过 20 个字；`color` 是图标底色的色相（0 到 359）；`icon` 从最后的列表里选。
- `collections`：有几种内容。种类和字段的名字只用英文字母、数字和下划线。每种最多 40 个字段；`title` 写哪个文字字段当标题；`about` 是写给以后要读写它的 Bot 看的。
- 字段的 `type`：`text` 一行文字，`long` 多行，`number` 数字（可加 `unit`），`bool`，`date` 日期（如 `2026-01-31`），`moment` 时刻（毫秒），`choice` 几选一（要写 `choices: [{"id": "a", "name": "甲"}]`），`member` 聊天里的人，`image` 一张图片，`images` 多张，`texts` 一组短文字。
- 字段还可以写 `required`、`default`、`hidden`（表单里不出现）。表单按字段写的先后排。
- 每一项另外可以有一个数字 `order`，用来手动排序，不用声明。
- `card`：没打开时在桌面上显示什么，从三种里选一种，由繁星画，不用写代码。不写就只有一个图标。
  - 一个数字：`{"style": "number", "collection": "rows", "field": "money"}`，把这个数字字段加起来；不写 `field` 就是有几项。
  - 一个列表：`{"style": "list", "collection": "rows", "done": [{"done": true}]}`，`done` 写什么样算完成：完成的不显示，直接打勾就写成第一种；不写 `done` 就没有勾。
  - 一张图片：`{"style": "image", "collection": "rows", "field": "photo"}`，显示最新的一张。
- `summary`：侧栏里名称下面那行，显示前两个不为 0 的，`where` 可以加条件，如 `{"collection": "rows", "where": {"done": false}, "text": "{n} 项没做"}`；都为 0 时显示 `empty`。
- `remind`（写在某种内容里）：`{"at": "时刻字段", "who": "人的字段", "unless": {"done": true}}`，到时间由繁星推送。要申请 `remind`。
- `permissions`：`members` 看有哪些成员，`images` 用图片，`remind` 发提醒，`say` 往聊天里发消息（每次都要人点一下）。只申请用得到的。
- `hosts`：要从哪些网站读数据，只写域名。不写就完全不能联网。
- `sample`：预览用的假数据，每种 3 到 8 项，写得像真的。`member` 字段留空，预览时轮流填上聊天里的人（只有一个人时另加一位“朋友”）；图片字段也留空。
- `format`：从 1 开始。改了旧字段的名字或含义时加 1，并在页面里写 `fan.convert`；只是加字段不用改。
- `news`：改旧插件时写一句这一版改了什么。

## 页面能用的 `fan`

```html
<div id="app"></div>
<script>
const {html, icon} = fan;
fan.draw(() => {
  const all = fan.items('rows').sort((a, b) => (b.day ?? '').localeCompare(a.day ?? ''));
  if (!all.length) return html`<div class="nothing">还没记账<br><button class="btn soft" data-new>记一笔</button></div>`;
  const total = all.reduce((n, r) => n + r.money, 0);
  return html`<div class="card" style="padding:14px 16px"><div class="dim small">一共花了</div><div class="big">${fan.number(total)}<small>元</small></div></div>
    <div class="label">每一笔</div>
    ${all.map(r => html`<div class="row"><button class="cover" data-row="${r.id}" aria-label="${r.what}"></button>
      ${r.pay && fan.face(r.pay, 36)}<span class="rm"><span class="t">${r.what}</span><span class="sub">${r.day ? fan.day(r.day) : ''}</span></span>
      <span class="right">${fan.number(r.money)} 元</span></div>`)}`;
});
const add = () => fan.edit('rows', {pay: fan.me, day: fan.today()});
fan.bar([{icon: 'plus', label: '记一笔', run: add}]);
fan.click('[data-new]', add);
fan.click('[data-row]', e => fan.edit('rows', e.dataset.row));
</script>
```

| 用法 | 作用 |
|---|---|
| `fan.draw(f)` | `f` 返回要显示的内容。内容、成员、深浅色一变就自动重画，不用自己刷新 |
| `` html`…${x}…` `` | 拼页面。放进去的文字自动转义；可以放另一段 `html`、数组；`false`、`null` 不显示 |
| `fan.items('rows')` | 这种内容的全部，每项有 `id`、各字段、`_by` 谁加的、`_at` 加的时间、`_changed` |
| `fan.item('rows', id)` | 其中一项 |
| `fan.put('rows', {字段}, id)` | 改一项，只写有变化的字段，`null` 表示清空；不写 `id` 就是新加 |
| `fan.remove('rows', id)`、`fan.batch([{collection, id, fields}])` | 删一项；一次改多项 |
| `fan.edit('rows', id)` | 打开繁星的表单改一项；`fan.edit('rows', {预先填的})` 新加一项。**优先用它，不要自己做表单** |
| `fan.form({title, fields, values, ok})` | 问几个值，字段写法和说明里一样；取消时得到 `null` |
| `fan.confirm({title, text, ok, danger})` | 问一句，得到 `true` 或 `false` |
| `fan.toast('…')` | 顶部提示一句 |
| `fan.bar([{icon, label, run}])` | 右上角的按钮，最多 3 个 |
| `fan.click('选择器', (元素, 事件) => …)` | 点击。写一次，对以后画出来的也有效 |
| `fan.me`、`fan.members`、`fan.name(id)`、`fan.face(id, 大小)` | 我的编号、所有成员、名字、头像。成员每个有 `id`、`name`、`kind`（人是 `user`，Bot 是 `bot`）。平分、轮流、统计人数时只算 `user`，还没有记录的人也要算 |
| `fan.pick(最多几张)`、`fan.view([编号], 第几张)` | 选图片（得到编号）、放大看 |
| `<img data-file="编号">` | 显示一张图片，快滚到时才加载 |
| `icon('plus', 大小)` | 一个图标 |
| `fan.day(日期)`、`fan.time(时刻)`、`fan.today()`、`fan.number(数)` | “明天”“3 月 5 日”；“09:30”；今天的日期；加千位分隔 |
| `fan.store.get(键)`、`fan.store.set(键, 值)` | 只在这次打开时记住的东西，如哪一栏收起 |
| `fan.say('…')` | 请使用者把一句话发到聊天里 |
| `fan.wide` | 现在是否放大到整页 |
| `fan.convert = (items, from) => items` | 把旧格式的内容换成新的；每项是 `{collection, id, body}` |

## 样式

已经有繁星的全部样式，自动适应深色、浅色和手机。**优先用现成的，少写自己的 CSS。**

- 列表：`.row`（里面放 `.rm` > `.t` 标题和 `.sub` 说明，右边 `.right`；`<button class="cover">` 让整行可点）；`.card` 把几行圈在一起；`.label` 小标题；`.nothing` 空的时候。
- 按钮：`.btn`，加 `.main` 主要、`.soft` 次要、`.no` 危险、`.sm` 小、`.wide` 占满一行、`.ic` 只有图标。
- 打勾：`<button class="ck tap y">`，`y` 表示勾上，里面放 `icon('check')`。
- 其他：`.big` 大数字，`.bar` 比例条（里面放 `<i style="flex:3">`），`.grid` 图片墙，`.seg` 几选一的切换，`.badge` 数字，`.dim` 浅色字，`.small` 小字，`.good`、`.warn`、`.bad` 颜色。
- 颜色只用变量：`--ink` 字、`--ink2` 次要的字、`--paper` 底、`--fill` 浅色块、`--line` 线、`--tint` 强调色（上面的字用 `--on-tint`）、`--good`、`--warn`、`--bad`。不要写死颜色。

## 规矩

- 宽度从 300 像素到整页都要好看；不要固定宽度，不要横向滚动。
- 按钮至少 34 像素高；只有图标的按钮写 `aria-label`。
- 文字简短，用平常的话。
- 图表用 SVG 或 `.bar` 自己画。不能引用外部的脚本、样式、字体和图片。
- 不能用 `iframe`、`link`、`meta`、`localStorage`、`onclick="…"`，也不能离开这个页面。
- 每个插件最多存 20 MB 内容，两个文件一共不超过 2 MB。
