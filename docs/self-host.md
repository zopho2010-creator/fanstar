# 从零跑通

装好服务器，手机和电脑连上来，再让 Bot 用上电脑里的 AI 程序。照顺序做，约 30 分钟，其中大半是第一次构建在跑。

1. [部署服务器](#1-部署服务器)
2. [连接手机和电脑](#2-连接手机和电脑)
3. [接上电脑后的三件事](#3-接上电脑后的三件事)
4. [升级、备份、恢复](#4-升级备份恢复)

## 1. 部署服务器

**Windows 电脑，自己和家人用：** 不用 Docker。安装 Windows 客户端，第一次打开时选“把这台电脑当服务器”，照着做完就行，跳到[第 2 节](#2-连接手机和电脑)。要知道的：

- 数据库、网关和网页都由客户端准备，全部在 `%LOCALAPPDATA%\fan-server`，只有这台电脑能直接访问。自带的数据库不影响你自己装的 PostgreSQL。
- 手机通过 Tailscale 连上，客户端会一步步引导；也可以只在这台电脑上用。
- 登录 Windows 后自动启动。电脑关机、睡眠，或重启后还没登录 Windows 时，所有人都连不上。
- 以后在管理后台的“服务器”里管理：网址、自动启动、备份、恢复和升级。每天 04:30 备份，保留 14 天；有第二块硬盘时放在那里。
- 卸载不删除数据；不再需要时自己删除上面的文件夹。

安装包从 [Releases](https://github.com/zopho2010-creator/fanstar/releases/latest) 下载 `fanstar-setup.exe`，服务器程序由它自己下载。没有签名，打开时要点“更多信息 → 仍要运行”。连不上 GitHub 时，用别的办法拿到同一页的 `server.json` 和 `fan-server-版本-windows-x64.zip`，和安装包放在同一个文件夹再打开。

自己打包：运行 `tools\pack.ps1 -Server`，要用的文件在 `server\dist`。打包前设置 `FAN_RELEASES=一个 HTTPS 地址`，安装包就从那里下载服务器程序。

**其他情况用 Docker：** 要一台能运行 Docker（含 Compose v2）的机器。第一次在这台机器上编译，建议有 4 GB 内存；装好后运行只要 1 核 1 GB。

```sh
git clone https://github.com/zopho2010-creator/fanstar.git fan && cd fan/deploy
cp .env.example .env
sed -i "s/^POSTGRES_PASSWORD=.*/POSTGRES_PASSWORD=$(openssl rand -hex 24)/; s/^FAN_SECRET_KEY=.*/FAN_SECRET_KEY=$(openssl rand -hex 32)/" .env
```

（Windows 上在 Git Bash 里运行这几条。）

再选一种打开方式。**不一定要有域名**：

| 方式 | 适合 | 要准备的 |
|---|---|---|
| **A. 自己的电脑 + Tailscale** | 自己和家人用 | 每台设备装 Tailscale；这台电脑要一直开着，不能睡眠 |
| **B. 服务器 + 域名** | 朋友、公司里的人用，对方什么都不用装 | 一台有公网地址的服务器和一个域名 |
| **C. 只在这台电脑上** | 先试试 | 无，打开 `http://localhost:8800` |

**A：** `.env` 里填这台电脑在 Tailscale 里的完整网址：

```env
FAN_ORIGINS=https://my-pc.tailxxxx.ts.net
```

然后在这台电脑上运行 `tailscale serve --bg 8800`。它会给出上面的网址，证书自动办好；第一次会让你打开一个网页，允许使用 HTTPS。手机装 Tailscale 并加入同一个网络，就能打开这个网址，不用公网地址，也不用在路由器上打开端口。手机上的 Tailscale 要保持连接，通常不能和别的 VPN 同时开。

**B：** 把域名解析到服务器，放行 80 和 443 端口，在 `.env` 里填两行。证书由自带的 Caddy 申请和续期。

```env
FAN_DOMAIN=fan.example.com
COMPOSE_PROFILES=https
```

启动，然后建管理员（密码至少 6 位，忘了密码也用这条命令重设）：

```sh
docker compose up -d --build
docker compose exec -e FAN_ADMIN_PASSWORD='你的密码' gateway fan-gateway admin admin
```

用 `admin` 登录。其他人用你发的邀请链接注册：通讯录 → 添加好友 → 新建邀请链接。

### 必须用 HTTPS

除了在服务器本机打开 `localhost`，用 `http://` 打开都**登录不了**：登录凭据只在加密连接里保存。通知、录音、添加到主屏幕和电脑端也都要 HTTPS。需要的是 HTTPS，不是域名：没有域名就用上面的方式 A。

### `FAN_ORIGINS` 和 `FAN_PROXIES`

用方式 B 时，这两项已经配好；方式 A 只填 `FAN_ORIGINS`。换成自己的 Nginx、隧道或 CDN 时再看：

| 变量 | 填什么 | 不对时的样子 |
|---|---|---|
| `FAN_ORIGINS` | 打开网页的完整地址，如 `https://fan.example.com`，几个用逗号分开。默认由 `FAN_DOMAIN` 得来 | 操作时提示“请求被拒绝，请刷新页面”；iPhone 收不到通知 |
| `FAN_PROXIES` | 反向代理的 IP，不能写网段或名字。默认是自带的 Caddy 和装在这台机器上的代理 | 所有人被当成同一个来访者，一个人输错几次密码，大家都登录不了 |

- 自己的 Nginx 要传真实域名和来访者，支持 WebSocket，并且不缓冲：

  ```nginx
  location / {
      proxy_pass http://127.0.0.1:8800;
      proxy_http_version 1.1;
      proxy_set_header Host $host;
      proxy_set_header X-Forwarded-For $remote_addr;
      proxy_set_header Upgrade $http_upgrade;
      proxy_set_header Connection $http_connection;
      proxy_buffering off;
      proxy_read_timeout 1h;
      client_max_body_size 40m;
  }
  ```
- 自带的 Caddy 前面还有 CDN 时，照 [deploy/Caddyfile](../deploy/Caddyfile) 开头的说明写上 CDN 的网段。
- 不要把 8800 端口直接开放到公网。

## 2. 连接手机和电脑

所有设备用同一个网址、同一个账户。下面的 `fan.example.com` 换成自己的网址；用 Tailscale 的，每台设备先加入同一个网络。

| 设备 | 怎么连 | 服务器要准备的 |
|---|---|---|
| **iPhone** | Safari 打开网址 → 分享 → 添加到主屏幕，从主屏幕打开 | 无 |
| **安卓** | 浏览器打开网址 → 菜单 → 添加到主屏幕，从主屏幕打开 | 无 |
| **Windows** | 打开 `网址/download` 安装，登录后点“添加”，不用配对码 | 放入安装包，见下 |
| **Linux** | 运行 `curl -fsSL https://fan.example.com/install.sh \| sh`，再输入配对码 | 无，程序已在镜像里（和服务器的 CPU 架构相同） |

**通知：** 在“我 → 通知”里打开“本设备通知”。iPhone 要先添加到主屏幕，并从主屏幕打开；其他设备用浏览器就行。通知经过浏览器厂商的服务，所以服务器要能访问 `web.push.apple.com`、`fcm.googleapis.com` 等地址；大陆网络下的安卓浏览器通常收不到。

**放入安装包：** 做好的文件放进 `deploy/clients/`，不用重启，下载页马上就有。

- Windows：从 [Releases](https://github.com/zopho2010-creator/fanstar/releases) 下载 `fanstar-windows-x64.zip`，里面的文件全部解压到 `deploy/clients/`。也可以自己做：在 Windows 上运行 `tools\pack.ps1`，把 `host\dist` 里的文件都复制过来。同一份安装包任何服务器都能用。没有签名，安装时要点“更多信息 → 仍要运行”。

没有安装包时，下载页的 Windows 一栏会写“暂未提供”，Linux 也一样。Windows 至少要放 `fan-host.exe`、`fan-watch.exe`、`package.json`、`package-lock.json` 这四个，才能用添加电脑页上的命令安装。

## 3. 接上电脑后的三件事

不接电脑也能用：“我 → 模型 API”填一个密钥，Bot 就能聊天。接上电脑后，Bot 还能用电脑里的 AI 程序改文件、运行命令。

### 一、核对配对码

Windows 客户端自动完成。用命令安装时，终端会显示 8 位配对码：

1. 网页上打开“电脑 → 添加电脑”，选这台电脑的系统，在“输入终端里显示的配对码”里填入。Windows 先点“改用命令安装”。
2. 核对电脑名称和配对码，点“添加”。**不是你自己电脑上显示的码，不要添加。**
3. 码 10 分钟内有效，过期后终端会显示新的。

### 二、登录 AI 程序

连上后，电脑的页面会列出找到的程序。**在这台电脑上登录过的，直接可用**，用的是同一个登录和额度。

| 看到的 | 怎么办 |
|---|---|
| 未登录，或“账户异常” | 点开这个程序，在“账户”里登录；或在电脑上打开它登录，再点电脑页右上角的“重新检查程序” |
| 未找到可用程序 | 先装一个，如 Claude Code 或 Codex，登录后“重新检查程序”。Linux 上如果装在 nvm 一类的目录里，再运行一次安装命令 |
| 需要先安装 Node.js | 从 nodejs.org 安装，再“重新检查程序” |
| 缺少转换程序 | 联网后自动安装。Linux 上装好 Node.js 后再运行一次安装命令 |
| 无法启动 | 先在电脑的终端里直接运行这个程序，看它自己报什么错 |
| 电脑离线 | 看电脑是否睡眠。Linux：`systemctl --user status fan-host`；退出 SSH 后就断开的，运行一次 `loginctl enable-linger` |

列表里没有的程序，只要支持 ACP，点“添加程序”填启动命令。更详细的情况看电脑上的 `host.log`：Windows 在 `%LOCALAPPDATA%\fan-host`，Linux 在 `~/.local/share/fan-host`。

### 三、导入以前的会话和记忆

新建第一个 Bot 时会直接问；以后在“电脑 → 这台电脑 → 这个程序 → 历史数据”里。电脑要在线，原文件不会改动。

- **导入会话：** 勾选会话和要放进的 Bot，每段成为一个话题，可以接着聊。不用额度。
- **导入记忆：** 支持 Claude Code 和 Codex。勾选项目，点“整理并导入”。由这个程序挑选和去重，**会用一些额度**；完成后可以逐条看，也可以整批撤销。

## 4. 升级、备份、恢复

都在 `deploy` 文件夹里运行。

**备份**（数据库、附件，以及打开密钥要用的 `.env`）：

```sh
mkdir -p backup && chmod 700 backup
docker compose exec -T postgres pg_dump -U fan -Fc fan > backup/fan.dump
docker compose exec -T gateway tar -C /app/data -czf - . > backup/data.tgz
cp .env backup/
```

再复制一份到别的机器。**丢了 `.env` 里的 `FAN_SECRET_KEY`，存过的模型密钥就打不开了。**

**升级：** 先备份，再运行下面两条。数据表启动时自动更新。

```sh
git pull
docker compose up -d --build
```

**恢复**到一台新机器：先放好备份里的 `.env`，再运行。**会覆盖现有的数据。**

```sh
docker compose up -d --wait postgres
docker compose exec -T postgres pg_restore -U fan -d fan --clean --if-exists --single-transaction < backup/fan.dump
docker compose run --rm -T --entrypoint tar gateway -C /app/data -xzf - < backup/data.tgz
docker compose up -d --build
```

## 遇到问题

| 现象 | 原因和办法 |
|---|---|
| 输对密码又回到登录页 | 网址不是 HTTPS，见[必须用 HTTPS](#必须用-https) |
| 网页打不开 | `docker compose ps` 看服务是否都在运行，`docker compose logs gateway` 看原因 |
| 没有证书 | 域名没有解析过来，或 80、443 端口没有放行：`docker compose logs caddy` |
| 改了 `POSTGRES_PASSWORD` 后连不上数据库 | 密码只在第一次启动时设定，改回原来的 |
| 模型 API 提示地址不允许 | 内网地址默认不能用。把 `主机名:端口` 写进 `FAN_API_HOSTS`。Ollama 在同一台机器上时，填 `172.30.77.1:11434`，并让 Ollama 监听这个地址 |
| Docker 说网段冲突 | 把 `docker-compose.yml` 里的 `172.30.77` 全部换成没有用到的网段 |

其他设置见 [deploy/.env.example](../deploy/.env.example) 和 [.env.example](../.env.example)，打包和发布见 [ops.md](ops.md)。
