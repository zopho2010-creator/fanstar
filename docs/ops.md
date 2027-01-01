# 运维和打包

第一次部署看 [从零跑通](self-host.md)。这里写 Linux 电脑端的安装、容器部署和回滚、备份恢复，以及 Windows 程序的签名。

## 1. Linux 电脑端一键安装（`H10`）

网关在 `GET /install.sh` 提供 POSIX `sh` 安装脚本（`gateway/pages/install.sh`），支持 `x86_64` 与 `aarch64` Linux，不要求 root 权限：

```sh
# 推荐：从网关直接获取（自动注入来源地址与 4 个文件的 SHA-256）
curl -fsSL https://<gateway>/install.sh | sh

# 常用参数（可传给 sh -s --）
curl -fsSL https://<gateway>/install.sh | sh -s -- \
  --url https://<gateway> \
  --dir "$HOME/.local/share/fan" \
  --name "my-linux-box" \
  --no-page
```

关键约定：
- **目录与权限**：非 root 默认安装到 `~/.local/share/fan/bin/`（root 默认 `/opt/fan/bin/`）；`fan-host` 与 `fan-watch` 设 `0755`；数据与凭据目录（默认 `~/.local/share/fan-host`）设 `0700`，`config.json` 与 `credential` 设 `0600`。
- **校验与更新**：脚本从 `/install/{name}` 下载 `fan-host`、`fan-watch`、`package.json`、`package-lock.json`，逐个核对网关注入的 SHA-256，校验失败立即中止。重复运行同一命令即可原地升级；若存在 `npm`，会在 `bin/adapters/` 内按锁文件执行 `npm ci --omit=dev --omit=optional --ignore-scripts`。
- **配对说明**：`fan-host pair --server <url> --data <dir>` 会在终端打印 8 位配对码，请在网页“电脑 → 添加电脑”里输入（`--pair <code>` 参数当前仅做格式校验并提示需在网页批准，不直接绕过确认）。
- **守护进程**：检测到可用的 `systemctl --user` 时，自动写入 `~/.config/systemd/user/fan-host.service` 并启用；无头服务器要在退出登录后仍然在线，请执行 `loginctl enable-linger $(id -un)`，脚本会提示。没有可用的 systemd 用户会话时（容器、WSL、用 `su` 切换的用户），脚本直接在后台启动，并打印电脑重启后要运行的命令：`nohup "<bin>/fan-watch" --data "<data>" >/dev/null 2>&1 &`。
- **卸载**：执行安装目录下的 `uninstall.sh`，会停用服务并移除 `bin/`，保留 Bot 工作目录与凭据。
- **网关前提**：Docker 镜像已自带和镜像同架构的 Linux 程序。不用 Docker 时，要自己编译 `fan-host` 与 `fan-watch`，连同 `host/adapters/{package.json,package-lock.json}` 放入 `FAN_HOST_DIST`（默认 `host/dist`，可以写几个文件夹，用逗号分开，前面的优先）。在 Windows 上用 `tools/pack.ps1 -Linux` 编译（只有 `x86_64`，静态程序，各发行版通用），第一次运行时下载并核对要用的工具。每次发布都要和 Windows 程序一起重新编译，不然 Linux 电脑收不到更新。
- **架构**：服务器只提供一种架构的 Linux 程序，脚本发现和电脑不同时会停下说明。
- **PATH**：服务会记住安装时的 `PATH`，所以装在 nvm 等目录里的程序也找得到；之后换了目录，重新运行一次脚本。

## 2. Docker、CI 与三环境发布 / 回滚

### 本地构建与 CI
- `Dockerfile` 采用三阶段构建：`web-builder`（`node:22-alpine` 构建 `web/dist`）→ `rust-builder`（`rust:1-alpine` 编译 `fan-gateway` 和 Linux 电脑端，都是静态的，各发行版通用）→ `runtime`（`debian:bookworm-slim` 非 root 用户 `fan` 运行）。镜像停止时用 `SIGINT`，网关会先把连接收好。
- `.dockerignore` 已排除 `.env`、`data/`、`target/`、`web/node_modules/`、备份文件与私钥。
- 构建与启动示例：
  ```sh
  docker build -t fan-gateway:<tag> .
  docker run --rm -p 8800:8800 \
    --env-file /path/to/env.prod \
    -v /path/to/fan-data:/app/data \
    fan-gateway:<tag>
  ```
- GitHub Actions（`.github/workflows/ci.yml`）在每次 push/PR 执行：
  1. `cargo clippy --locked -p fan-gateway -- -D warnings`
  2. `cargo test --locked -p fan-gateway --test modules`（模块边界、表归属、禁止 Harness 命名）
  3. `cargo test --locked -p fan-gateway --lib`
  4. `web/`：`npm ci`、`npm run check`（`tsc --noEmit && oxlint src`）、`npm run build`
  5. `bash -n` 与 `sh -n` 脚本语法检查

### 三环境（本机 / 测试 / 正式）发布与回滚
- **配置隔离**：所有环境差异仅通过环境变量传入（见 `.env.example`），密钥、`.p8`、数据库密码绝不入库。正式环境务必显式设置 `FAN_SECRET_KEY`（多份网关共享同一值）并配置 `FAN_ORIGINS`、`FAN_PROXIES`。
- **同包推进**：同一镜像标签先在测试环境验收，通过后再切到正式环境，避免二次构建引入差异。
- **数据库变更三步走**：按“先加字段/表（向后兼容）→ 发布新程序 → 后续版本再删旧字段”推进，确保新旧网关可并行运行。
- **健康检查与回滚**：
  - 每次切换后核对 `GET /api/health`（返回 `{"ok":true,"version":"..."}`）、长连接与错误日志（不含聊天正文）。
  - 保留上一版镜像标签；若异常，5 分钟内将编排指向旧标签并重启即可回滚（不回退向后兼容的数据库新增列）。

## 3. PostgreSQL 备份与定期恢复演练

> 备份统一保存在**本地**，不在 VPS 上长期留存备份；删除任何服务器临时副本前必须核对本地副本的完整性与 SHA-256。

### 一致性快照备份
```sh
# 仅传入本地备份目录；凭据通过环境变量或 .pgpass 提供，禁止硬编码密码
export FAN_DATABASE_URL='postgresql://fan@127.0.0.1:5433/fan'
./deploy/backup-pg.sh --dir /path/to/local/backups --keep 14
```
- 使用 `pg_dump --format=custom` 生成一致性快照，自动运行 `pg_restore --list` 验证可读取后才落盘，并生成 `.sha256` 清单。
- **主密钥另存**：数据库中的加密凭据依赖 `FAN_SECRET_KEY`（或 `FAN_DATA_DIR/secret.key`），每次变更/备份需将其与数据库备份分开安全保管；丢失后已存密钥无法解密。

### 每天自动从服务器取一份（Windows）
```powershell
tools\backup.ps1 -From <ssh 名称> -To <备份文件夹> -Keys <密钥文件夹> -Daily 04:30   # 登记成 Windows 计划任务
tools\backup.ps1 -From <ssh 名称> -To <备份文件夹> -Keys <密钥文件夹>               # 马上取一份
tools\backup.ps1 -From <ssh 名称> -To <备份文件夹> -Check                          # 把最新一份恢复到临时库，数一遍，再删掉
```
- 每份包含数据库和用户上传的附件，默认留最近 14 份，结果记在备份文件夹的 `log.txt`。服务器上不留任何文件。
- 主密钥（服务器的 `.env`）放进另一个文件夹，密钥换过时旧的也留着。两个文件夹都只有本人和管理员能读。
- 需要 PowerShell 7.4、能免密码登录服务器的 ssh，以及本机的 PostgreSQL 工具（`FAN_PG`）。电脑当时关着或没有登录，下次能运行时补上。

### 定期恢复演练
至少每月在独立空库上完成一次真实恢复（不能只备份不演练）：
```sh
export FAN_DATABASE_URL='postgresql://fan@127.0.0.1:5433/fan_drill'
./deploy/restore-pg.sh /path/to/local/backups/fan-<timestamp>.dump --clean --yes
```
演练核对项：
- [ ] `.sha256` 校验通过，`pg_restore --list` 正常。
- [ ] 单事务恢复零报错完成。
- [ ] 核心表（`users`、`chats`、`messages`、`bots`、`machines`、`runs`）行数合理。
- [ ] 临时启动网关指向演练库并确认 `/api/health` 正常；确认后销毁演练库。

## 4. Windows 程序签名

`tools/pack.ps1` 做出的程序和安装包没有签名，Windows 第一次打开时可能提示“未知发布者”。有代码签名证书的，打包后自己用 `signtool` 签。

## 自定义程序（ACP）

支持 Agent Client Protocol（ACP）的其他程序，在电脑页点“添加程序”。要改更多设置时，写进电脑端数据目录里的 `config.json`（Windows 是 `%LOCALAPPDATA%\fan-host`），保存后几秒内生效：

```json
{
  "server": "https://…",
  "acp": [
    {
      "id": "my-cli",
      "name": "我的程序",
      "command": "my-cli",
      "args": ["acp"],
      "modes": {"ask": "default", "full": "yolo"}
    }
  ]
}
```

| 字段 | 说明 |
|---|---|
| `id` | 1 到 32 位小写字母、数字、`-`、`_`；不能和自带的程序相同，用过后不要再改 |
| `command`、`args`、`env` | 怎么启动；`command` 可以是 PATH 里的名字或完整路径 |
| `modes` | 四种权限（`read`、`ask`、`edits`、`full`）对应它自己的哪个模式，一般不用写。写了就只能选这里有、程序也确实提供的 |
| `permissions` | 没有 `modes` 时可以选哪几种权限。不写时：程序有平常会询问的模式（如 `default`），就有 `ask`、`edits` 和 `full`；有只看不改的模式（如 `plan`），就有 `read`；两种都认不出来，就只有 `full`。选 `ask`、`edits` 时繁星把程序放在会询问的模式里，由繁星按权限回答；**不询问就动手的程序，权限管不住它**，不要给它写 `ask` 和 `edits` |
| `ranges` | 它打开每个文件前都会询问，填 `true` 后才能在“不允许运行命令”时分享给好友。填错会让好友看到范围外的文件；有 `modes` 时必须包含 `ask` |
| `hides` | 不传给它的环境变量开头，例如 `["OPENAI"]` |
| `steer` | 工作中插话的方式：`no`（默认）、`extension`、`prompt` |
| `mcp_prefix`、`skills_dir`、`mcp_config` | 它给繁星工具加的名字前缀，以及自己的 Skill 文件夹和 MCP 配置，都可以不写 |

写错时：正在运行的电脑端继续用上一份；重启时会说明哪里有误。没有额度和一键更新。登录：已知能在网页登录的（Copilot、Cursor、Kimi、Grok、Crush）可以在电脑页登录；其他的在电脑上打开它登录，再重新检查。

常见程序的启动参数记在 `host/src/harness/known.json`（来自 ACP 官方登记表），`command` 写它的名字时会自动补上名称和需要的设置。例如 OpenCode 默认不询问就动手，繁星启动它时会让它先询问。

12-30 在 Windows 上用隔离的主目录逐家试过，工具是 `cargo run -p fan-tests --example acp_trial`。**模型是假的，没有用真账号**：

| 情况 | 程序 |
|---|---|
| 对话、写文件、运行命令都行，每种权限都符合 | OpenCode 1.19.6 和 2.7.0、GitHub Copilot 1.0.129、Gemini CLI 0.74.1、Qwen Code 0.35.0、Kimi Code 2.11.1、Kilo 7.11.3、goose 1.64.0、Crush 1.2.1、Mistral Vibe 3.2.8、iFlow 0.5.19、Grok Build 1.0.122（单独的 `mkdir`、`touch` 它当作无害，不问）、Cline 3.0.77 |
| 能用，只能选 `full` | Pi（pi-acp 0.0.36，另要装 `pi`；它从不询问） |
| 能用，运行命令没成 | GLM Agent 1.21.1（它在 Windows 上找不到 `sh`） |
| 能启动，要登录账号才能继续，之后没试 | Cursor、Devin、Amp、Factory Droid、Auggie、Junie、CodeBuddy、Qoder、MiniMax |
| 没有通 | OpenClaw：要先开着它自己的网关 |
| 没试 | Kiro、OpenHands、Hermes |

- goose 和 Cline 不说明自己是在改文件，所以选 `edits` 时改文件也会先问。
- Amp 在 Windows 上要用官方安装包里的 `amp.exe`；用 npm 装的 `amp.cmd` 收不了繁星给的参数，会报错。
- Cline 用自己的模型 API 时，要在 `env` 里写 `CLINE_API_KEY`、`CLINE_PROVIDER` 和 `CLINE_MODEL`，它不读平常的设置。
