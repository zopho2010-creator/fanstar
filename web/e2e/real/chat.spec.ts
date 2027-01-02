import {expect, test, type Page} from '@playwright/test';
import {say, World} from './world';

/** One server for all of them, in this order; each has a chat or messages of its own. */
test.describe.configure({mode: 'serial'});
let world: World, boss: Page, ann: Page;
const errors: string[] = [];
test.beforeAll(async ({browser}) => {
  test.setTimeout(300_000);   // the first time it compiles
  world = await World.start();
  [boss, ann] = await Promise.all([world.enter(browser, 'boss'), world.enter(browser, 'ann', {width: 390, height: 844})]);
  for (const page of [boss, ann]) page.on('pageerror', e => errors.push(e.message));
});
test.afterAll(async () => { await world?.stop(); });
const open = (page: Page, chat: string) => page.goto(`${world.at.url}/chat/${chat}`);
const talk = (page: Page) => page.locator('.msgs');

test('what one person writes the other one reads', async () => {
  await Promise.all([open(boss, world.at.group), open(ann, world.at.group)]);
  await say(boss, '@ann 周六见');
  await expect(talk(ann).getByText('周六见')).toBeVisible();
  await say(ann, '好的');
  await expect(talk(boss).getByText('好的')).toBeVisible();
});

test('another site under this address learns who is signed in', async ({request}) => {
  const who = (page: Page) => page.evaluate(() => fetch('/api/me').then(r => r.json()));
  expect(await who(boss)).toMatchObject({username: 'boss', is_admin: true});
  expect(await who(ann)).toMatchObject({username: 'ann', is_admin: false});
  expect((await request.get(`${world.at.url}/api/me`)).status()).toBe(401);
});

test('a Bot answers, also after the page was opened again', async () => {
  const [bot] = world.at.bots;
  await open(boss, bot.chat);
  await say(boss, '你好');
  await expect(talk(boss).getByText('收到：你好')).toBeVisible();
  await boss.reload();
  await expect(talk(boss).getByText('收到：你好')).toBeVisible();
});

test('it asks before it runs something, and does it once allowed', async () => {
  await say(boss, '!run echo 你好\n!say 运行完了');
  await boss.getByRole('button', {name: '允许', exact: true}).click();
  await expect(talk(boss).getByText('运行完了', {exact: true})).toBeVisible();
});

test('a task is one card with what it looked at, and what ends later is a message of its own', async () => {
  const dot = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
  await say(boss, `!plan 看登录页+ 改颜色+\n!look 登录页.png ${dot}\n!later 1 打包安装程序 | !say 打包好了\n!say 改好了`);
  await boss.getByRole('button', {name: '允许', exact: true}).click();
  await expect(talk(boss).getByText('改好了', {exact: true})).toBeVisible();
  const card = boss.locator('.job').filter({hasText: '已完成'}).last();
  await card.getByRole('button', {name: /^已完成/}).click();
  await expect(card.getByText('计划，2 项全部完成')).toBeVisible();
  await expect.poll(() => card.getByRole('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1);
  await expect(talk(boss).getByText('打包好了', {exact: true})).toBeVisible();
  await expect(boss.locator('.job').last().getByText('后台任务已结束')).toBeVisible();
  await expect(boss.locator('.job').last().getByText(/^打包安装程序，/)).toBeVisible();
});

test('it stops when told to', async () => {
  await say(boss, '!wait 60\n!say 不该出现');
  await boss.getByRole('button', {name: '停止'}).click();
  await expect(talk(boss).getByText('已停止').first()).toBeVisible();   // stopped before it was read, the message can still be gone on with
  await expect(talk(boss).getByText('不该出现', {exact: true})).toHaveCount(0);
});

test('what is written while the server is away arrives once', async () => {
  await world.tell('gateway off');
  await say(boss, '断线时写的');
  await world.tell('gateway on');
  await expect(talk(boss).getByText('收到：断线时写的')).toBeVisible({timeout: 20_000});
  await expect(talk(boss).getByText('断线时写的', {exact: true})).toHaveCount(1);
});

test('its owner opens what a Bot may do to the group, and is still the one who is asked', async () => {
  const [bot] = world.at.bots, row = boss.locator('.row', {hasText: '允许群成员操作电脑'}), page = `${world.at.url}/chat/${world.at.group}/bot/${bot.id}`;
  await open(ann, world.at.group);
  await say(ann, `@${bot.name} !run echo 甲\n!say 甲之后`);
  await expect(talk(ann).getByText('甲之后', {exact: true})).toBeVisible();
  await boss.goto(page);
  await expect(row).toContainText('不能运行命令');
  await row.getByRole('switch').click();
  await expect(row).toContainText('命令前需你确认');
  // Full access is asked about once more, because it is for everybody here.
  await boss.getByRole('button', {name: /操作权限/}).click();
  await boss.getByRole('button', {name: /完全访问/}).click();
  await expect(boss.getByRole('alertdialog')).toContainText('允许群成员完全访问？');
  await boss.getByRole('alertdialog').getByRole('button', {name: '取消'}).click();
  await expect(boss.getByRole('alertdialog')).toHaveCount(0);
  await open(boss, world.at.group);
  await say(ann, `@${bot.name} !run echo 乙\n!say 乙之后`);
  await expect(boss.getByRole('button', {name: '允许', exact: true})).toBeVisible();
  await expect(ann.getByRole('button', {name: '允许', exact: true})).toHaveCount(0);
  await expect(talk(ann).getByText('乙之后', {exact: true})).toHaveCount(0);
  await boss.getByRole('button', {name: '允许', exact: true}).click();
  await expect(talk(ann).getByText('乙之后', {exact: true})).toBeVisible();
  await ann.goto(page);
  await expect(ann.getByRole('switch', {name: '允许群成员操作电脑'})).toBeDisabled();
});

test('the list names every Bot at work, and none while the computer is away', async () => {
  const [one, two] = world.at.bots, line = boss.locator('.list .row').filter({hasText: '周末出游'});
  await open(boss, world.at.group);
  await say(boss, `@${one.name} @${two.name} !wait 8\n!say 都好了`);
  await expect(line).toContainText(`${one.name}、${two.name} 正在输入`);
  await world.tell('computer off');
  await expect(line).toContainText('电脑离线');
  await expect(line).not.toContainText(/工作中|正在输入/);
  await world.tell('computer on');
});

test('a plugin is the same for everybody, and is laid out by everyone alone', async () => {
  await Promise.all([open(boss, world.at.group), open(ann, world.at.group)]);
  const beside = boss.locator('.insp');
  await beside.getByRole('button', {name: '待办', exact: true}).click();
  const frame = boss.frameLocator('iframe');
  // A press is not lost when the plugin is drawn again before it is let go.
  await frame.getByText('添加待办').hover();
  await boss.mouse.down();
  await boss.evaluate(() => { const root = document.documentElement; root.dataset.theme = root.dataset.theme === 'dark' ? 'light' : 'dark'; });
  await expect(frame.locator('html')).toHaveAttribute('data-theme', 'dark');
  await boss.mouse.up();
  await boss.getByLabel('标题').fill('订门票');
  await boss.getByRole('button', {name: '添加', exact: true}).last().click();
  await expect(frame.getByText('订门票')).toBeVisible();
  // Still open after the page was opened again; then ticked off on the desk by somebody else.
  await boss.reload();
  await expect(frame.getByText('订门票')).toBeVisible();
  await ann.getByRole('button', {name: '插件', exact: true}).click();
  await ann.getByRole('button', {name: '完成“订门票”'}).click();
  await expect(ann.getByText('全部完成')).toBeVisible();
  await beside.getByRole('button', {name: '返回'}).click();
  await expect(beside.getByText('全部完成')).toBeVisible();
  // Moved by one, it stays where it was for the other.
  const [task, album] = [beside.getByRole('button', {name: '调整待办'}), beside.getByRole('button', {name: '调整相册'})];
  await beside.getByRole('button', {name: '摆放插件'}).click();
  await expect(task).toBeVisible();
  const above = async () => (await task.boundingBox())!.y < (await album.boundingBox())!.y;
  expect(await above()).toBe(true);
  await album.hover();
  await boss.mouse.down();
  const to = (await task.boundingBox())!;
  await boss.mouse.move(to.x + 60, to.y + 40, {steps: 12});
  await boss.mouse.up();
  await expect.poll(above).toBe(false);
  await beside.getByRole('button', {name: '完成', exact: true}).click();
  await boss.reload();
  const y = async (page: Page, name: string) => (await page.getByRole('button', {name, exact: true}).last().boundingBox())!.y;
  await expect(beside.getByRole('button', {name: '相册', exact: true})).toBeVisible();
  expect(await y(boss, '相册')).toBeLessThan(await y(boss, '待办'));
  expect(await y(ann, '相册')).toBeGreaterThan(await y(ann, '待办'));
});

test('what was not sent yet is still there after the page was opened again, its picture too', async () => {
  await open(ann, world.at.group);
  const box = ann.getByLabel('发消息');
  await box.fill('还没写完');
  await box.evaluate((el, data) => {
    const files = new DataTransfer();
    files.items.add(new File([Uint8Array.from(atob(data), c => c.charCodeAt(0))], '合影.png', {type: 'image/png'}));
    el.dispatchEvent(new ClipboardEvent('paste', {clipboardData: files, bubbles: true, cancelable: true}));
  }, 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==');
  await expect(ann.getByRole('button', {name: '发送'})).toHaveClass(/send/);
  await ann.reload();
  await expect(box).toHaveValue('还没写完');
  await expect(ann.getByRole('img', {name: '合影.png'})).toBeVisible();
  await ann.getByRole('button', {name: '发送'}).click();
  await expect(box).toHaveValue('');
  await expect(ann.getByRole('button', {name: '移除 合影.png'})).toHaveCount(0);

  // The other one opens it and keeps it.
  await open(boss, world.at.group);
  await talk(boss).getByRole('button', {name: '查看图片 合影.png'}).click();
  const viewer = boss.locator('.yarl__portal_open');
  await expect.poll(() => viewer.locator('.yarl__slide_current img').evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth)).toBe(1);
  const [kept] = await Promise.all([boss.waitForEvent('download'), viewer.getByRole('button', {name: 'Download'}).click()]);
  expect(kept.suggestedFilename()).toBe('合影.png');
  await boss.keyboard.press('Escape');
  await expect(viewer).toHaveCount(0);
});

test('a Bot has several topics, and a branch goes on from a message', async () => {
  const [bot] = world.at.bots;
  await open(boss, bot.chat);
  await expect(talk(boss).getByText('收到：你好')).toBeVisible();
  await boss.locator(`.chatrow a[href="/chat/${bot.chat}"]`).dblclick();
  await expect(boss.getByRole('button', {name: '新话题的资料'})).toBeVisible();
  // Nothing was said in it: it is in no list, and whoever leaves it leaves nothing behind.
  await expect(boss.locator('.kids')).toHaveCount(0);
  await expect(boss.getByRole('button', {name: '展开话题'})).toHaveCount(0);
  await say(boss, '整理文档');
  await expect(talk(boss).getByText('收到：整理文档')).toBeVisible();
  await expect(boss.getByRole('button', {name: '整理文档的资料'})).toBeVisible();
  await expect(talk(boss).getByText('收到：你好')).toHaveCount(0);
  await talk(boss).getByText('收到：整理文档').click({button: 'right'});
  await boss.getByRole('menuitem', {name: '从这里分支'}).click();
  await expect(talk(boss).getByText('从“整理文档”的聊天分出，带上了之前的内容')).toBeVisible();
  await say(boss, '接着做');
  await expect(talk(boss).getByText('收到：').last()).toContainText('接着做');
  await expect(boss.locator('.kids').getByRole('link')).toHaveCount(0);   // folded away, and the open one is the row itself
  await boss.getByRole('button', {name: '展开话题'}).click();
  await expect(boss.locator('.kids').getByRole('link')).toHaveCount(2);
  await boss.getByRole('button', {name: '额度和上下文'}).click();
  await expect(boss.locator('.menu')).toContainText('上下文');
  // Made shorter by hand, and back: only the last time can be taken back, and only once.
  const undo = talk(boss).getByRole('button', {name: '撤销', exact: true});
  await boss.locator('.menu').getByRole('button', {name: '压缩', exact: true}).click();
  await expect(talk(boss).getByText('上下文已压缩')).toBeVisible();
  await boss.keyboard.press('Escape');
  await undo.click();
  await expect(talk(boss).getByText('已恢复压缩前的上下文')).toBeVisible();
  await expect(undo).toHaveCount(0);
});

test('a topic is handed over to another Bot, and is a topic there too', async () => {
  const [, other] = world.at.bots;
  await boss.locator('.kids').getByRole('link', {name: '整理文档', exact: true}).first().click({button: 'right'});
  await boss.getByRole('menuitem', {name: '转交给其他 Bot'}).click();
  const over = boss.getByRole('dialog', {name: '转交“整理文档”'});
  await expect(over.getByText('收到：整理文档')).toBeVisible();
  await over.getByRole('button', {name: other.name}).click();
  await over.getByRole('button', {name: '转交', exact: true}).click();
  await expect(boss.getByRole('button', {name: '整理文档的资料'})).toContainText(other.name);
  await expect(talk(boss).getByText('的交接')).toBeVisible();
  await expect(talk(boss).getByText('收到：').last()).toBeVisible();
  await open(boss, other.chat);
  await expect(talk(boss).getByText('的交接')).toHaveCount(0);   // the other chat with that Bot is left alone
});

test('what is forwarded to a Bot begins a topic of its own, with the word that goes with it', async () => {
  const [bot] = world.at.bots;
  await open(boss, world.at.group);
  await say(boss, '周六去植物园');
  const here = boss.url();
  await expect(async () => {   // it has a menu as soon as the server has it
    await talk(boss).getByText('周六去植物园', {exact: true}).last().click({button: 'right'});
    await expect(boss.getByRole('menuitem', {name: '转发'})).toBeVisible({timeout: 1000});
  }).toPass();
  await boss.getByRole('menuitem', {name: '转发'}).click();
  await boss.getByRole('dialog', {name: '转发给'}).getByRole('button', {name: bot.name, exact: true}).click();
  const to = boss.getByRole('alertdialog', {name: '发送给'});
  await expect(to).toContainText('周六去植物园');
  await to.getByLabel('添加留言').fill('帮我列个清单');
  await to.getByRole('button', {name: '发送'}).click();
  await expect(boss.getByText('已转发').first()).toBeVisible();
  expect(boss.url()).toBe(here);
  await boss.locator('.chatrow').getByRole('link', {name: bot.name, exact: true}).click();
  await expect(boss.getByRole('button', {name: '帮我列个清单的资料'})).toBeVisible();
  await expect(talk(boss).getByText('周六去植物园').first()).toBeVisible();
  await expect(talk(boss).getByText('收到：').last()).toContainText('帮我列个清单');
});

test('several forwarded at once are one card for people and all of it for a Bot', async () => {
  const [bot] = world.at.bots;
  await open(boss, world.at.group);
  await say(boss, '车票我来买');
  await say(boss, '午饭在园里吃');
  await talk(boss).getByText('车票我来买', {exact: true}).last().click({button: 'right'});
  await boss.getByRole('menuitem', {name: '多选'}).click();
  await boss.getByRole('button', {name: '选中这条'}).last().click();
  await boss.getByRole('button', {name: '转发', exact: true}).click();
  await boss.getByRole('dialog', {name: '转发给'}).getByRole('button', {name: bot.name, exact: true}).click();
  await boss.getByRole('alertdialog', {name: '发送给'}).getByRole('button', {name: '发送'}).click();
  await expect(boss.getByText('已转发').first()).toBeVisible();
  await boss.locator('.chatrow').getByRole('link', {name: bot.name, exact: true}).click();
  const card = talk(boss).getByRole('button', {name: 'boss的聊天记录'});
  await expect(card).toContainText('2 条');
  await expect(talk(boss).getByText('收到：').last()).toContainText('聊天记录到这里为止');   // it repeats the last line of what it was given
  await card.click();
  await expect(boss.getByRole('dialog', {name: '聊天记录'})).toContainText('车票我来买');
  await boss.keyboard.press('Escape');
});

test('what a Bot would do in my name happens once I agree', async () => {
  const [bot, other] = world.at.bots;
  await open(boss, bot.chat);
  await say(boss, `!tool message_propose {"to": "ann", "text": "周六九点见"}\n!tool group_propose {"title": "植物园", "people": ["ann"], "bots": ["${other.name}"]}\n!say 请确认`);
  const message = boss.getByRole('region', {name: '发送到“ann”'}), group = boss.getByRole('region', {name: '创建群聊“植物园”'});
  await expect(group).toContainText('邀请 1 位好友、1 个 Bot');
  await message.getByRole('button', {name: '编辑后发送'}).click();
  const box = boss.getByRole('dialog', {name: '发送到“ann”'});
  await box.getByLabel('消息内容').fill('周六十点见');
  await box.getByRole('button', {name: '发送', exact: true}).click();
  await expect(message).toHaveCount(0);
  await group.getByRole('button', {name: '创建', exact: true}).click();
  await expect(group).toHaveCount(0);
  await talk(boss).locator('.ev').filter({hasText: '已创建群聊“植物园”'}).getByRole('button', {name: '打开'}).click();
  await expect(talk(boss).getByText('创建了群聊')).toBeVisible();
  await open(boss, bot.chat);
  await talk(boss).locator('.ev').filter({hasText: '已发送到“ann”'}).getByRole('button', {name: '打开'}).click();
  await expect(talk(boss).getByText('周六十点见', {exact: true})).toBeVisible();
  const there = boss.url().split('/').pop()!;
  await open(ann, there);
  await expect(talk(ann).getByText('周六十点见', {exact: true})).toBeVisible();
});

test('a friend has a Bot on a shared computer until it is taken back', async () => {
  await boss.goto(`${world.at.url}/me/machines`);
  await boss.getByRole('button', {name: '分享给好友'}).click();
  await boss.getByRole('dialog').getByRole('button', {name: 'ann'}).click();
  await boss.getByRole('dialog').getByRole('button', {name: '分享', exact: true}).click();
  await expect(boss.locator('.row', {hasText: '，仅自己的文件夹'})).toContainText('ann');
  // She gets a card, and makes a Bot of her own with it.
  await ann.goto(world.at.url);
  await ann.getByRole('link', {name: 'boss'}).click();
  await ann.locator('.card', {hasText: '分享的电脑'}).getByRole('button', {name: '新建 Bot'}).click();
  await ann.getByLabel('名称').fill('小帮手');
  await ann.getByRole('button', {name: '创建'}).click();
  await expect(ann.getByRole('button', {name: '小帮手的资料'})).toBeVisible();
  // Her first one: there is something to say to it, and the guide goes on until she puts it away.
  await ann.getByRole('button', {name: '介绍一下你能做什么'}).click();
  await expect(ann.getByLabel('发消息')).toHaveValue('介绍一下你能做什么');
  await expect(ann.getByLabel('发消息')).toBeFocused();   // the cursor goes to the end a moment later
  await say(ann, '你好');
  await expect(ann.getByRole('button', {name: '介绍一下你能做什么'})).toHaveCount(0);
  await expect(talk(ann).getByText('收到：你好')).toBeVisible();
  const chat = ann.url(), guide = ann.getByRole('region', {name: '开始使用'});
  await ann.goto(world.at.url);
  await expect(guide.getByText('新建第一个 Bot')).toBeVisible();
  await expect(guide.getByRole('button', {name: '新建第一个 Bot'})).toHaveCount(0);   // done
  await guide.getByRole('button', {name: '关闭'}).click();
  await expect(guide).toHaveCount(0);
  await ann.goto(`${world.at.url}/me/profile`);
  await expect(ann.locator('.row', {hasText: '称呼'})).toContainText('ann');
  await ann.goto(chat);
  // Its owner of the computer sees with whom, not what they have there.
  await expect(boss.getByText('小帮手')).toHaveCount(0);
  await boss.getByRole('link', {name: 'ann'}).click();
  await boss.getByRole('button', {name: '收回分享'}).click();
  await boss.getByRole('alertdialog').getByRole('button', {name: '收回'}).click();
  await expect(talk(ann).getByText(/^boss已停止分享/)).toBeVisible();
  await expect(talk(ann).getByText('收到：你好')).toBeVisible();
  await expect(ann.getByRole('button', {name: '更换'})).toBeVisible();
});

test('a friend leaves a message with the assistant, until its owner switches that off', async () => {
  const [bot] = world.at.bots;
  await boss.goto(`${world.at.url}/me/assistant`);
  await boss.getByRole('switch', {name: '启用'}).click();
  await boss.getByRole('dialog', {name: 'Bot'}).getByRole('button', {name: bot.name}).click();
  await expect(boss.getByRole('switch', {name: '启用'})).toBeChecked();
  await ann.goto(world.at.url);
  await ann.getByRole('link', {name: 'boss'}).click();
  await talk(ann).getByRole('button', {name: '查看boss的资料'}).first().click({button: 'right'});
  await expect(ann.locator('.hd')).toContainText('boss的留言助手');
  await say(ann, '帮我转达一句');
  await expect(talk(ann).getByText('收到：帮我转达一句')).toBeVisible();
  await boss.getByRole('switch', {name: '启用'}).click();
  await expect(boss.getByRole('switch', {name: '启用'})).not.toBeChecked();
  await say(ann, '还在吗');
  await expect(ann.getByText('留言助手已停用').first()).toBeVisible({timeout: 20_000});
});

test('a phone lets a computer in by its code', async ({browser}) => {
  const screen = await (await browser.newContext({viewport: {width: 1280, height: 800}})).newPage();
  const asked = screen.waitForResponse(r => r.url().endsWith('/api/login/requests'));
  await screen.goto(world.at.url);
  const {code} = await (await asked).json() as {code: string};
  await expect(screen.getByRole('img', {name: '二维码'})).toBeVisible();
  // What the camera of a phone opens.
  await ann.goto(`${world.at.url}/scan/${code}`);
  await ann.getByRole('button', {name: '登录', exact: true}).click();
  await expect(ann.getByRole('heading', {name: /^已在 .+ 上登录$/})).toBeVisible();
  await expect(screen.locator('.rail')).toBeVisible();
  await ann.goto(`${world.at.url}/scan/${code}`);
  await expect(ann.getByRole('button', {name: '登录', exact: true})).toHaveCount(0);
  await screen.context().close();
});

test('nothing went wrong in the pages', () => { expect(errors).toEqual([]); });
