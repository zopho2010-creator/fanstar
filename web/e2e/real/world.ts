import {spawn, type ChildProcess} from 'node:child_process';
import {existsSync} from 'node:fs';
import path from 'node:path';
import {createInterface} from 'node:readline';
import type {Browser, Page} from '@playwright/test';

const root = path.resolve(import.meta.dirname, '../../..'), rust = process.env.FAN_RUST ?? path.join(root, '../runtime/rust');
interface Made { url: string; password: string; group: string; bots: Array<{id: string; chat: string; name: string}> }

/** What `tests/examples/world.rs` starts. */
export class World {
  private constructor(private readonly child: ChildProcess, private readonly next: () => Promise<string>, readonly at: Made) {}
  static async start(): Promise<World> {
    const env = {...process.env};
    if (existsSync(path.join(rust, 'cargo'))) Object.assign(env, {RUSTUP_HOME: path.join(rust, 'rustup'), CARGO_HOME: path.join(rust, 'cargo'), PATH: path.join(rust, 'cargo/bin') + path.delimiter + (env.PATH ?? env.Path)});
    const child = spawn('cargo', ['run', '-q', '-p', 'fan-tests', '--example', 'world'], {cwd: root, env, stdio: ['pipe', 'pipe', 'inherit']});
    const lines = createInterface({input: child.stdout!})[Symbol.asyncIterator]();
    const next = async () => { const line = await lines.next(); if (line.done) throw new Error('the server did not start'); return line.value; };
    return new World(child, next, JSON.parse(await next()) as Made);
  }
  async tell(what: 'gateway off' | 'gateway on' | 'computer off' | 'computer on') { this.child.stdin!.write(what + '\n'); await this.next(); }
  async stop() { const over = new Promise(done => this.child.once('exit', done)); this.child.stdin!.end(); await over; }
  /** A browser of its own, signed in through the page. */
  async enter(browser: Browser, name: string, viewport = {width: 1280, height: 800}): Promise<Page> {
    const page = await (await browser.newContext({viewport})).newPage();
    await page.goto(this.at.url);
    await page.getByLabel('账户名').fill(name);
    await page.getByLabel('密码').fill(this.at.password);
    await page.getByRole('button', {name: '登录'}).click();
    await page.getByLabel('账户名').waitFor({state: 'detached'});
    return page;
  }
}
export const say = async (page: Page, text: string) => {
  await page.getByLabel('发消息').fill(text);
  await page.getByRole('button', {name: '发送'}).click();
};
