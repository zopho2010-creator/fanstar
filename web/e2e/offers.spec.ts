import {expect, test} from '@playwright/test';
import type {News} from '../src/protocol';
import {checkPage, setup} from './check';
import {DIRECT_BOT_CHAT} from './mocks/chats';

// What a Bot proposes to do in my name: a card below its reply and among what waits for me, and nothing before I agree.

const offered = (kind: string, what: object, n = 1) => ({id: `t_${kind}_${n}`, run_id: 'r_1', bot_id: 'b_dev', state: 'open', kind, what});
const MESSAGE = offered('message', {chat: 'c_group', user: null, name: '产品开发群', text: '周六 9 点半出发去植物园，中午在门口吃本帮菜。\n老周开车，穿双舒服的鞋。', messages: []});
const GROUP = offered('group', {title: '装修', users: ['u_bob'], bots: ['b_dev', 'b_api']});
const BOT = offered('bot', {id: 'b_dev', persona: '只做页面和样式，说话简短。改动前先说明会影响哪里。', model: 'gpt-4.1', effort: 'low', account: ''});
const chat = (...offers: object[]) => [{...DIRECT_BOT_CHAT, offers} as unknown as News];

test('a message for another chat is sent as it stands, or changed first', async ({page}, info) => {
  const guards = await setup(page, info, chat(MESSAGE, offered('message', {chat: null, user: 'u_bob', name: '老周', text: '', messages: ['m_d2']}, 2)));
  await page.goto('/chat/c_direct_bot');
  const card = page.getByRole('region', {name: '发送到“产品开发群”'});
  await expect(card).toContainText('周六 9 点半出发去植物园');
  await expect(page.getByRole('region', {name: /老周|周行远/})).toContainText('已经核对过了');
  await checkPage(page, info, 'offer-message', guards);
  const sent = page.waitForRequest(r => r.url().endsWith('/proposals/t_message_1/accept'));
  await card.getByRole('button', {name: '发送', exact: true}).click();
  expect((await sent).postDataJSON()).toEqual({what: {}});
  await card.getByRole('button', {name: '编辑后发送'}).click();
  const box = page.getByRole('dialog', {name: '发送到“产品开发群”'});
  await box.getByLabel('消息内容').fill('周六 10 点出发');
  await checkPage(page, info, 'offer-message-edit', guards);
  const changed = page.waitForRequest(r => r.url().endsWith('/proposals/t_message_1/accept'));
  await box.getByRole('button', {name: '发送', exact: true}).click();
  expect((await changed).postDataJSON()).toEqual({what: {text: '周六 10 点出发'}});
  await expect(box).toHaveCount(0);
  const no = page.waitForRequest(r => r.url().endsWith('/proposals/t_message_1/ignore'));
  await card.getByRole('button', {name: '忽略'}).click();
  await no;
});

test('a new group shows who would be in it', async ({page}, info) => {
  const guards = await setup(page, info, chat(GROUP));
  await page.goto('/chat/c_direct_bot');
  const card = page.getByRole('region', {name: '创建群聊“装修”'});
  await expect(card).toContainText('邀请 1 位好友、2 个 Bot');
  await expect(card).toContainText('文档审校');
  await checkPage(page, info, 'offer-group', guards);
  await card.getByRole('button', {name: '编辑后创建'}).click();
  const box = page.getByRole('dialog', {name: '创建群聊'});
  await expect(box.getByLabel('群名称')).toHaveValue('装修');
  await box.getByRole('button', {name: '移除文档审校'}).click();
  await box.getByLabel('群名称').fill('新家装修');
  await checkPage(page, info, 'offer-group-edit', guards);
  const made = page.waitForRequest(r => r.url().endsWith('/proposals/t_group_1/accept'));
  await box.getByRole('button', {name: '创建', exact: true}).click();
  expect((await made).postDataJSON()).toEqual({what: {title: '新家装修', users: ['u_bob'], bots: ['b_dev']}});
});

test('other settings of a Bot stand beside those it has', async ({page}, info) => {
  const guards = await setup(page, info, chat(BOT));
  await page.goto('/chat/c_direct_bot');
  const card = page.getByRole('region', {name: '修改“星河”'});
  for (const text of ['工作账户', 'alice@example.com', 'GPT-5 Codex', 'GPT-4.1', '负责代码实现与排查', '只做页面和样式']) await expect(card).toContainText(text);
  await checkPage(page, info, 'offer-bot', guards);
  await card.getByRole('button', {name: '编辑后修改'}).click();
  const box = page.getByRole('dialog', {name: '修改“星河”'});
  await expect(box.getByText('操作权限')).toHaveCount(0);
  await box.getByLabel('人设').fill('只做页面');
  await box.getByRole('button', {name: '账户'}).click();
  await page.getByRole('dialog', {name: '账户'}).getByRole('button', {name: '工作账户'}).click();
  await checkPage(page, info, 'offer-bot-edit', guards);
  const changed = page.waitForRequest(r => r.url().endsWith('/proposals/t_bot_1/accept'));
  await box.getByRole('button', {name: '修改', exact: true}).click();
  expect((await changed).postDataJSON()).toEqual({what: {persona: '只做页面', model: 'gpt-4.1', effort: 'low', account: null}});
});

test('what a Bot proposes waits for me with everything else', async ({page}, info) => {
  const guards = await setup(page, info, chat(MESSAGE));
  await page.goto('/waiting');
  const card = page.getByRole('region', {name: '发送到“产品开发群”'});
  await expect(card).toContainText('星河');
  await card.scrollIntoViewIfNeeded();
  await checkPage(page, info, 'offer-waiting', guards);
  await card.getByRole('button', {name: '发送', exact: true}).click();
  await expect(page.getByText('已发送')).toBeVisible();
});
