import {expect, test} from '@playwright/test';
import {say, World} from './world';

// The folder of a topic, with a real repository on the real computer program.

test.describe.configure({timeout: 180_000});

test('the folder is listed, and once it is a repository its branches are shown, looked at and merged', async ({browser}) => {
  const world = await World.start();
  try {
    const page = await world.enter(browser, 'boss'), box = page.getByRole('dialog'), talk = page.locator('.msgs');
    await page.goto(`${world.at.url}/chat/${world.at.bots[0].chat}`);
    const look = async () => { await page.getByRole('button', {name: '额度和上下文'}).click(); await page.getByRole('button', {name: /^目录/}).click(); };
    const work = async (steps: string[], done: string) => {
      await say(page, [...steps, `!say ${done}`].join('\n'));
      for (const _ of steps) await page.getByRole('button', {name: '允许', exact: true}).click();
      await expect(talk.getByText(done, {exact: true})).toBeVisible();
    };
    await work(['!write notes/会议.md 下周一上线'], '写好了');
    await look();
    await box.getByRole('button', {name: 'notes'}).click();
    await box.getByRole('button', {name: '会议.md'}).click();
    await expect(page.getByRole('dialog').getByText('下周一上线')).toBeVisible();
    await page.getByRole('button', {name: '取消'}).last().click();
    await box.getByRole('button', {name: '返回'}).click();
    await expect(box.getByText('不是 Git 仓库，直接在目录里修改。')).toBeVisible();
    await box.getByRole('button', {name: '关闭'}).click();

    const me = 'git -c user.name=x -c user.email=x@localhost';
    await work(['!run git init -q -b main', `!run ${me} commit -q --allow-empty -m 开始`], '仓库好了');
    await work(['!run git worktree add -q -b feat/night ../night', '!write ../night/new.txt 1', '!run git -C ../night add -A', `!run ${me} -C ../night commit -q -m 夜间`], '分支好了');
    await look();
    await expect(box.getByText('本话题新建，1 个文件未合并')).toBeVisible();
    await page.screenshot({path: '../test-results/folder-real.png'});
    await box.getByRole('button', {name: 'feat/night'}).click();
    await expect(page.getByText('feat/night，1 个文件，未合并')).toBeVisible();
    await page.getByRole('button', {name: '合并'}).click();
    await expect(page.getByText('已合并到主目录')).toBeVisible();
  } finally { await world.stop(); }
});
