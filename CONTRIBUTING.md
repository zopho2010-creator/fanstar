# 参与开发

后端和电脑端用 Rust，页面用 React 和 TypeScript，数据库是 PostgreSQL。

发现安全漏洞请不要公开提 Issue，按[安全说明](SECURITY.md)私下告诉我们。

## 代码结构

| 目录 | 内容 |
|---|---|
| `gateway/` | 服务器：消息、权限、数据 |
| `host/` | 电脑端：通过 [ACP](https://agentclientprotocol.com) 连接各种 AI 程序 |
| `protocol/` | 服务器和电脑端共用的协议 |
| `web/` | 网页，手机上可以添加到主屏幕（PWA） |
| `desktop/` | Windows 客户端 |
| `server/` | 在 Windows 上不用 Docker 运行服务器 |
| `mock/`、`tests/` | 模拟的 AI 程序，以及用它跑的测试 |

## 本地运行

需要 Rust、Node.js 和 PostgreSQL。把 `.env.example` 复制成 `.env`，填写 `FAN_DATABASE_URL`，然后：

```sh
git config core.hooksPath tools/hooks    # 提交前自动检查
npm ci --prefix web && npm run build --prefix web
cargo run -p fan-gateway                 # http://127.0.0.1:8800
```

Windows 上也可以直接运行 `tools\start.ps1`：编译、启动数据库和服务器，第一次会让你设置管理员。加上 `-Computer`，会把这台电脑临时接上来。

## 测试

测试用模拟的 AI 程序，不消耗额度。运行前先编译：

```sh
cargo build --workspace --bins
FAN_ONLY_MOCK=1 cargo test --locked -p fan-tests
npm run check --prefix web && npm test --prefix web
npm run e2e --prefix web                 # 页面测试，要先 build
```

改了行为，就加上或修改对应的测试。

## 约定

- 服务器、页面和电脑端的公共代码不写某一家 AI 程序的名字，差异只放在 `host/src/harness/`。
- 已发布的数据库迁移和协议字段只加不改。
- 只用允许商用的依赖，并记在 [docs/licenses.md](docs/licenses.md)。
- 不提交密钥、数据库、备份和个人数据。
- README 有中文和英文（`README.en.md`）两份，改一份时另一份一起改。

## 贡献的许可

繁星按 [AGPL-3.0](LICENSE) 发布，同时提供商业授权。提交代码即表示：这些内容是你写的，或者你有权提交；你同意它按 AGPL-3.0 发布，并允许繁星的作者把它放进商业授权的版本。著作权仍归你。

接口见 [docs/api.md](docs/api.md)，打包和发布见 [docs/ops.md](docs/ops.md)。
