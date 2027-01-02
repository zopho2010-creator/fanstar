<div align="center">

<img src="web/public/icon.svg" width="88" alt="">

# Fanstar 繁星

**A self-hosted chat app where AI can join the group.**

A single spark can start a prairie fire.

[简体中文](README.md) · English

[Shortcuts](#shortcuts) · [Features](#features) · [Install](#install) · [Getting started](#getting-started) · [What's new](CHANGELOG.en.md) · [FAQ](#faq)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/group-dark.png">
  <img src="docs/images/group-light.png" width="860" alt="Three friends and two Bots building a small app in a group chat: one friend's Bot made a colour poll, and an idea that came up along the way was saved to the shared to-do list">
</picture>

</div>

<br>

> The interface and the detailed docs are in Chinese only for now. Where this page names a button, the Chinese label is given next to it.

Fanstar (繁星, "a sky full of stars") started with a few everyday problems:

- I wanted my parents to be able to use AI.
- Planning a trip with friends meant copying and pasting between the AI and the group chat.
- When coding with a friend, I wanted to use their front-end AI and couldn't.
- I use Claude Code, Codex and Antigravity side by side. Each has its own accounts, memory, Skills and MCP servers, and switching means starting over.

So in Fanstar, AI lives in the chat itself. An AI here is called a Bot. It is a member of the group like everyone else: `@` it and it answers, and everybody sees the same work and the same result. A Bot can run on a model API, or on the AI programs on your own computer, where it can edit files and run commands for you.

It is for people who use several AI programs or several computers, for friends and teams who work with AI together, and for anyone who wants to make AI easy for their family.

## Shortcuts

Many actions have no visible button. One rule covers most of them: **right-click on a computer, long-press on a phone.** It works on messages, chats and avatars.

| You want to | Computer | Phone |
|---|---|---|
| Start a new topic with a Bot | Click the Bot in the list twice | Tap the Bot in the list twice |
| `@` someone in a group | Right-click their avatar, or type `@` | Long-press their avatar, or type `@` |
| Quote (引用), forward (转发) or branch from a message (从这里分支) | Right-click the message | Long-press the message |
| Pin (置顶), mute (免打扰) or delete a chat (删除聊天) | Right-click the chat | Long-press the chat. Or swipe right to pin, left to mute or delete (archive, 归档, for a Bot) |
| Search chats, files and settings | `Ctrl` + `K` (`⌘` + `K` on a Mac) | Tap the search box above the list |
| Switch models, compact the context or use a Skill | Type `/` in a chat with your own Bot | Type `/` in a chat with your own Bot |
| Send a picture or file | Drag it into the chat, or press `Ctrl` + `V` | Tap ＋ |
| Speak instead of typing | | Hold the message box and speak; let go to send, slide up to cancel |
| Arrange plugins | Hold a plugin, then drag | Long-press a plugin, then drag |

Speaking instead of typing needs a speech-to-text service that the administrator sets up first. The [guide (in Chinese)](docs/guide.md#2-快捷键和手势) lists every shortcut and gesture.

## Features

Grouped by what you want to do. Each feature comes with an example and the steps.

| You want to | Go to |
|---|---|
| Use several computers, AI programs and accounts in one place | [Computers, programs and accounts](#computers-programs-and-accounts) |
| Have AI change code, tidy up files or write documents | [Bots that do real work](#bots-that-do-real-work) |
| Finish something with several Bots or several people | [Working together](#working-together) |
| Put small tools such as to-dos, expenses or check-ins next to a chat | [Plugins](#plugins) |
| Chat with friends and colleagues | [Chat](#chat) |
| Have AI remember your habits and agreements | [Memory and ability packs](#memory-and-ability-packs) |
| Make AI easy for your parents or partner | [For the family](#for-the-family) |
| Look after your own server | [Running it yourself](#running-it-yourself) |

### Computers, programs and accounts

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/computers-dark.png">
  <img src="docs/images/computers-light.png" width="760" alt="Two computers, one of them with Claude Code, Codex and Antigravity">
</picture>
</div>

#### Several computers at once

Connect the computers you have at home, at work or on a server. Each Bot works on the one you choose, and you can write to all of them from any device.

- **Example:** From your phone at work, have a Bot on the desktop at home sort photos while another one runs tests on your work laptop. Both show up in the same chat list.
- **How:** Open Computers → Add computer (电脑 → 添加电脑) and follow the steps for your system, once per computer. Then choose ＋ → New Bot (新建 Bot) and pick the computer, program and folder under Run (运行).

#### Several AI programs on one computer

Claude Code, Codex and Antigravity are detected once they are installed. Other programs that support ACP can be added, see [Supported AI programs](#supported-ai-programs).

- **Example:** Make a "Backend" Bot with Claude Code, a "Review" Bot with Codex and a "Pages" Bot with Antigravity. All three sit in one list instead of three windows.
- **How:** Open the computer and choose New Bot (新建 Bot) next to a program. If yours isn't listed, choose Add program (添加程序).

#### Several accounts for one program

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/accounts-dark.png">
  <img src="docs/images/accounts-light.png" width="620" alt="Claude Code signed in with two accounts, each with its remaining quota and reset time">
</picture>
</div>

Stay signed in with a personal and a work account at the same time, and choose which one each Bot uses. Works with Claude Code, Codex and Antigravity.

- **Example:** Your own project runs on your personal account and the company's project on the work account. Both Bots work at once, each on its own quota.
- **How:** Computers → open the program → Add account (添加账户) and sign in. Then choose the account in the Bot's profile under Run → Account (运行 → 账户). When you remove an account, you can move its Bots to another one in the same step.

#### Check your quota at any time

- **Example:** Before a big task you see that only 6% of the 5-hour quota is left and that it resets in two hours, so you switch accounts first.
- **How:** In a private chat with a Bot, open the round icon at the top right. It shows the remaining quota, the reset time and how full the context is, and you can change the model there. The page of each program lists the quota of every account.

#### Switch program, account or computer without starting over

Memory, Skills and MCP servers belong to the Bot, not to the program. After a switch the chat history stays, and the new program is given the recent conversation.

- **Example:** Halfway through a task with Claude Code you want to try Codex. Just switch: it knows where you were and what was agreed.
- **How:** Bot profile → Run (运行), then change the computer, program or account.

#### Bring along earlier sessions and memory

- **Example:** Import last week's unfinished Claude Code session from the command line. It becomes a topic, and you carry on from your phone.
- **How:** Computers → open the program → Import sessions (导入会话) or Import memory (导入记忆). Memory can be imported from Claude Code and Codex. Duplicates and outdated entries are left out, and you can undo the whole import.

#### No program installed: use a model API

Anything compatible with OpenAI or Anthropic works, including models you host yourself, such as Ollama (addresses in your own network have to be [allowed in the configuration](docs/self-host.md) first). Such a Bot chats, looks at pictures and makes plugins, and it answers even while your computers are off. It cannot work on a computer.

- **Example:** Give the family group a Bot that runs on DeepSeek. It uses none of your subscriptions and doesn't depend on your computer.
- **How:** Me → Model APIs → Add (我 → 模型 API → 添加), choose a provider, paste the key and choose Test (测试). Then create a Bot that uses it. Balance and usage are shown there too.

#### Look after a computer from elsewhere

- **Example:** Start a Bot before you leave, set Prevent sleep (防止睡眠) to "while a Bot is working" (Bot 工作时), and turn the screen off. The computer keeps going and may sleep once the work is done.
- **How:** Automatic updates (自动更新), Prevent sleep and turning the screen off are listed below each computer on the Computers page. The last two are for Windows only.

#### Supported AI programs

| | Programs |
|---|---|
| **Detected automatically** | Claude Code, Codex, Antigravity, DSH |
| **Can be added; chatting, editing files, running commands and permissions all tested** | OpenCode, GitHub Copilot, Gemini CLI, Qwen Code, Kimi Code, Grok Build, Cline, goose, Kilo, Crush, Mistral Vibe, iFlow |
| **Can be added, with limits** | Pi (full access only), GLM Agent (cannot run commands on Windows) |
| **Starts, needs an account, not tested further** | Cursor, Devin, Amp, Factory Droid, Auggie, Junie, CodeBuddy Code, Qoder CLI, MiniMax Code |
| **Start command prepared, not tested** | Kiro CLI, OpenHands, Hermes |

Everything below the first row connects through [ACP](https://agentclientprotocol.com). Install the program, then choose Add program (添加程序) on the computer's page. A program that is not listed can be added too if it supports ACP: enter its start command. These programs were tested on Windows with a simulated model, not with real accounts. They have no quota display or one-click updates. Tested versions and details are in [docs/ops.md](docs/ops.md#自定义程序acp) (Chinese).

Keeping other group members read-only currently works with Claude Code, Codex and Antigravity. With any other program, others can only call the Bot in a group once its owner turns on "Let group members operate the computer" (允许群成员操作电脑).

No AI program installed? A Bot can use a model API directly, as long as it is compatible with OpenAI or Anthropic.

### Bots that do real work

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/task-dark.png">
  <img src="docs/images/task-light.png" width="520" alt="A Bot fixed a login timeout: the files it changed and the steps it took">
</picture>
</div>

#### Hand over a task and see how it is done

- **Example:** Write "login keeps timing out, please fix it". The Bot finds the cause, changes the code, runs the tests and tells you what it changed.
- **How:** Just send a message. You can see which step it is on. Afterwards, open the card for its plan, every step and every changed line. File paths in the answer open with a click.

#### Decide how far it may go, and approve from your phone

- **Example:** It may edit files on its own but has to ask before running a command. You are out for dinner, your phone notifies you, you read the command and tap Allow (允许).
- **How:** Bot profile → Run → Permissions (运行 → 操作权限): read only, ask every time, edit automatically, or full access. Everything that waits for your decision is collected under Waiting for you (待处理) at the top of the chat list.

#### Change your mind halfway

- **Example:** It is working on a page when you remember that the button should be blue. Write it, choose Send now (立即发送), and it knows right away. If it is heading the wrong way, stop it.
- **How:** Keep writing as usual. Messages wait in line until the Bot is free; for urgent ones choose Send now below the message. The square next to the message box stops the Bot.

#### One Bot, several things at once

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/topics-dark.png">
  <img src="docs/images/topics-light.png" width="760" alt="Four topics below one Bot, each working in its own branch, and a tree that shows where the branches started and which are merged">
</picture>
</div>

Open a topic for each thing. Topics have separate contexts and don't get in each other's way, but share the Bot's memory.

- **Example:** One topic fixes the login timeout, one builds a night mode and one tidies up the documentation, all at the same time.
- **How:** Double-click the Bot in the chat list to start a new topic, or right-click or long-press it and choose New topic (新话题).

#### Branch off from a message to try another way

- **Example:** The Bot offered two solutions and you took the first. Now you'd like to see the second one. Branch off from that message and the original topic stays as it is.
- **How:** Right-click or long-press the message → Branch from here (从这里分支).

#### Look at the changes, then merge or discard

If the working folder is a Git repository, every topic works on its own branch, so nothing gets overwritten.

- **Example:** The night mode changed 5 files. If you like it, merge it. If not, discard it, and the main folder stays untouched.
- **How:** In a private chat with the Bot, open the round icon at the top right → Folder (目录). Open a branch to see its changes, then choose Merge (合并) or Discard (放弃). If the folder holds several repositories, you can open them one by one and look inside.

#### Get the result as a file

- **Example:** "Make a spreadsheet of this month's bills and send it to me." It arrives in the chat, and you can open it on your phone.
- **How:** Just ask. Files can be up to 200 MB each. The original stays on the Bot's computer, which has to be online when you download it.

#### Have it read a file

- **Example:** A friend posts a quote in the group. `@` your Bot and ask "what got more expensive since last time?" It finds both files and compares them.
- **How:** Send the file, or say which one you mean. PDF, Word, Excel, PowerPoint and text work; text in scans and pictures does not. Bots without a computer can read files too.

#### Let it write messages and start groups, and confirm

<div align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/confirm-dark.png">
  <img src="docs/images/confirm-light.png" width="520" alt="The Bot has written up the plan for Saturday for the camping group, with buttons to send it, edit it first or ignore it">
</picture>
</div>

- **Example:** Say "write up the plan for Saturday and send it to the camping group". The Bot shows you the message, and it is only sent when you choose Send (发送). Starting a group or changing a Bot's model works the same way.
- **How:** Just ask in a private chat with your own Bot. You can edit it first or ignore it. Whatever you have not decided yet is listed under Waiting for you (待处理).

#### Let it look through old chats

- **Example:** You discussed the price of the tiles with someone but can't remember in which group. Ask, and the Bot tells you which chat it was and who said it.
- **How:** Just ask in a private chat with your own Bot. It only searches chats you can see, and it can't do this in a group.

#### Let another Bot take over

- **Example:** The backend is done. Hand the whole topic to the Bot that builds the pages, with the conversation, the changed files and the related memory.
- **How:** Right-click or long-press the topic → Hand over to another Bot (转交给其他 Bot). Choose what goes along and preview it before you send.

#### Commands and a shorter context

- **Example:** After a long conversation answers get slow, so enter `/compact`. For a stronger model, enter `/model`. The program's own commands and Skills are listed as well.
- **How:** Type `/` in a chat with your own Bot. The context is also shortened by itself when it is nearly full, and you can set at which size.

### Working together

#### Use a friend's Bot

- **Example:** You write backends, and a friend has a Bot that is good at pages. They add it to the group, you write `@Pages make a login page`, and both of you see the work and the result.
- **How:** Choose ＋ → New group (创建群聊), add your friend, and each of you adds your own Bots. If others should be able to add your Bot, turn on Join other people's groups (加入他人群聊) in its profile first.

#### Split work between several Bots

- **Example:** Make a group with just you and three Bots and write "build a sign-up page". The coordinator splits it into API, pages and tests, `@`s the others and sums up the results for you.
- **How:** Open the group's name at the top of the chat and choose a Bot as coordinator (负责人). Bots pass work on to each other and stop to ask you after 10 handovers; you can change that number.

#### Have the work reviewed

- **Example:** Add a to-do "the home page must not wrap on phones", assign it to a Bot and name yourself as reviewer. When the Bot is done, it waits for you. If it isn't right, send it back with the reason and the Bot continues. The reviewer can also be another Bot, just never the one that did the work.
- **How:** Open an item in the to-do list (待办) and fill in who does it, who reviews it and what counts as done. Messages can become to-dos too: right-click or long-press → Add to to-dos (添加到待办).

#### One project, Bots on different computers

- **Example:** You and a friend each use your own computer. Both Bots write on their own branches and see each other's code through the same Git repository.
- **How:** The group's owner enters the address under Shared repository (共享仓库), and the owner of each Bot agrees to pushing. It uses the Git login that is already on that computer.

#### Decide what others may do with your Bot

- **Example:** Friends may have your Bot look things up in the code or make a poll, but not change files. Open it up only in groups you work with and trust.
- **How:** Open your Bot in the group → Let group members operate the computer (允许群成员操作电脑). It is set per group and off by default. Even when it is on, only you approve what needs approval.

#### Share your computer with a friend

- **Example:** A friend has no AI program. Share your desktop, and they create their own Bot on it. It only gets a folder of its own and can't see your files. The chats and memory are theirs, the quota is yours.
- **How:** Computers → open the computer → Share with a friend (分享给好友). Choose the programs and the files it may use; you can take it back at any time. Some subscriptions must not be shared, so check the terms first.

### Plugins

Small tools next to the chat. Everyone in the group, people and Bots, works on the same copy. Every chat comes with a to-do list and a photo album; for anything else, ask a Bot.

#### Keep ideas that come up along the way

- **Example:** While you discuss the login page, someone says "we could add car sharing later". `@` a Bot and write "note that down", and it is on the to-do list instead of forgotten.
- **How:** Just tell the Bot. The chat shows a line with what it changed, and Undo (撤销) takes it back.

#### Have a Bot make one

You don't need to write code or have a computer connected. A Bot on a model API can do it too.

- **Example:** Working out with friends? "Make a check-in sheet, once a day for each of us, and show who keeps going the longest." On a trip, ask for one that tracks who paid what and who owes whom.
- **How:** Say what you want → open the preview → say what to change → choose Add to chat (添加到聊天). Everyone can use it right away, with nothing to install.

#### Go back when a change was a bad idea

- **Example:** You had the check-in sheet count by week and the old one was better, so you go back to the previous version.
- **How:** Plugins → open the plugin → Versions (历史版本) → Use this version (使用此版本), then update the chats that use it. If a plugin fails, one click sends the error to a Bot to fix.

#### Reminders

- **Example:** Add "meet at nine on Saturday" to the to-do list with a reminder, and your phone notifies you in time.
- **How:** Open the item and fill in the date and the reminder, or have a Bot do it. Turn on notifications on your phone first under Me → Notifications (我 → 通知).

#### Share plugins

- **Example:** A friend likes your expense tracker: send it, and they can put it into their own groups. If another team runs its own Fanstar, export it to a file for them.
- **How:** Open the plugin → Share (分享), Publish to market (发布到市场) or Export file (导出文件). Plugins from others can be imported from the market, a file, a URL or GitHub. Only the plugin is shared, never what is in it.

Plugins cannot reach the internet or read your chats and logins. If one needs more than that, you are shown what it asks for before you add it.

### Chat

Even without a Bot, it is a complete chat app: private and group chats, pictures, files, voice messages, emoji, quoting and recalling. Computer, phone and tablet share one account and stay in sync. Messages sent while you are offline are kept and delivered once you are back.

<div align="center">
<img src="docs/images/phone-record.png" width="250" alt="Several messages forwarded to a group as one chat record">&nbsp;&nbsp;
<img src="docs/images/phone-record-open.png" width="250" alt="The opened chat record shows who said what and when">
</div>

#### Pass on a conversation

- **Example:** Yesterday you asked a Bot about the rules of the campsite. Select those messages and forward them to the group. They arrive as one chat record that opens with a tap, so they don't flood the chat.
- **How:** Right-click or long-press a message → Select (多选), then forward the ones you picked. Forwarded to a Bot, they start a new topic and it takes it from there.

#### Open files right in the chat

- **Example:** A colleague sends an Excel sheet of expenses. Tap it on your phone and read it, with no other app.
- **How:** Tap a file in the chat. Pictures, PDF, Word, Excel, web pages, code and text all open in place; pinch or double-tap to enlarge. Word and Excel files can be read but not edited so far.

#### Find what was said

- **Example:** You only remember that somebody mentioned a campsite. Search for the word and get matching messages, groups, topics and files together.
- **How:** Press `Ctrl` + `K` or use the search box above the list. The magnifier at the top right searches only the current chat.

#### Speak instead of typing

- **Example:** On the go, hold the message box, say a sentence and let go: it is sent as text. To send your voice, hold the microphone instead.
- **How:** On a phone, hold the message box or the microphone; slide up to cancel. Turning speech into text needs a speech service that the administrator sets up first.

### Memory and ability packs

#### Remember agreements

- **Example:** Say "run the tests before you commit" once. In another topic, days later, the Bot still knows.
- **How:** Bots note things down by themselves. To pick something yourself, right-click or long-press a message → Save as memory (保存为记忆). What a Bot saved is listed on its task card or below its reply, where you can read it and delete anything wrong. All of it is under Memory (记忆) in the Bot's profile.

#### Make every Bot follow your habits

- **Example:** Write "start with the conclusion, skip the pleasantries", and every Bot of yours answers that way.
- **How:** Me → your own picture → Personal preferences (个人偏好). They are not used in groups.

#### Set up Skills and MCP servers once, use them in several programs

- **Example:** Put a Skill you already have in Claude Code into an ability pack, and a Bot that runs on Codex can use it too.
- **How:** Me → Ability packs → New (我 → 能力包 → 新建). Tick what is already on your computer or enter it by hand, then choose the pack in the Bot's profile.

### For the family

<div align="center">
<img src="docs/images/phone-group.png" width="250" alt="A group chat on a phone">&nbsp;&nbsp;
<img src="docs/images/phone-approve.png" width="250" alt="Approving a command on a phone">&nbsp;&nbsp;
<img src="docs/images/phone-plugins.png" width="250" alt="Plugins on a phone">
</div>

#### AI for your parents

- **Example:** Make a family group and add a Bot. Mom takes a picture of the washing machine, `@`s the Bot and asks which setting is right for a down jacket, and the whole family sees the answer.
- **How:** Contacts → Add friend → New invitation link (通讯录 → 添加好友 → 新建邀请链接) and send it. They choose a username and password, and need no AI software and no AI account. On a phone it runs in the browser; add it to the home screen and it works like an app.

#### A Bot that takes messages for you

- **Example:** You are travelling when a friend writes. The message assistant says you will be back on Sunday, asks what it is about and sends you a summary.
- **How:** Me → Message assistant (我 → 留言助手). Choose a Bot, write a few words on what you are up to and turn it on (启用). It cannot see your memory or your other chats.

### Running it yourself

- **Example:** A friend forgot their password, so you reset it. Someone says a Bot doesn't answer, and the list of runs shows why.
- **How:** Administrators open `your-address/admin` for users, runs, storage, feedback and speech-to-text. Everyone can export their own data and close their account under Me → Account and security (我 → 账户与安全).

All features, shortcuts and gestures are in the [user guide](docs/guide.md) (Chinese).

## How it works

```mermaid
flowchart LR
  A["Browsers, phones, Windows client"] <--> B["Your server<br>chats, plugins, memory"]
  B <--> C["Your computer<br>Claude Code, Codex, ..."]
  B <--> D["A friend's computer<br>their AI programs"]
  B <--> E["Model APIs"]
```

The server stores the chats and plugins and delivers messages to every device. A small program on each connected computer starts the AI program there when a task arrives, and sends the progress back. It connects out to the server, so your computer at home needs no public address and no open ports on the router.

The logins of the AI programs, and the files your Bots change, stay on their own computers.

## Install

You need a machine with Docker; your own computer will do. The first run builds everything locally, so 4 GB of memory is recommended. After that, 1 CPU core and 1 GB are enough. On Windows, run these commands in Git Bash.

```sh
git clone https://github.com/zopho2010-creator/fanstar.git fan && cd fan/deploy
cp .env.example .env
sed -i "s/^POSTGRES_PASSWORD=.*/POSTGRES_PASSWORD=$(openssl rand -hex 24)/; s/^FAN_SECRET_KEY=.*/FAN_SECRET_KEY=$(openssl rand -hex 32)/" .env
docker compose up -d --build
docker compose exec -e FAN_ADMIN_PASSWORD='your password' gateway fan-gateway admin admin
```

Open `http://localhost:8800` on that machine, sign in as `admin` with the password you just set, and follow the page to create your first Bot.

At this point only that machine can open it. There are two ways to let phones and other people in. Both are described in the [deployment guide](docs/self-host.md) (Chinese), together with upgrades, backups and restoring:

- **On a computer at home, through Tailscale.** No server or domain to buy, which suits you and your family. Every device needs Tailscale, and the computer has to stay on.
- **On a server with a domain.** Others just open the address, which suits friends and colleagues. Certificates are handled for you.

A Windows computer can also be the server without Docker, using the Windows client. Download `fanstar-setup.exe` from [Releases](https://github.com/zopho2010-creator/fanstar/releases/latest), choose “把这台电脑当服务器” (use this computer as the server) when it first opens, and follow the steps. Details are in the [deployment guide](docs/self-host.md#1-部署服务器).

## Getting started

1. **Add a computer.** Open Computers → Add computer (电脑 → 添加电脑) and connect the computer that has your AI programs. [How to connect](docs/self-host.md#2-连接手机和电脑)
2. **Start a group of Bots.** Create two or three Bots, write down what each one is for, then choose ＋ → New group (＋ → 创建群聊) and add them.
3. **Bring in your friends.** Create an invitation link under Contacts → Add friend (通讯录 → 添加好友) and send it. Once they have signed up, add them to the group. They need to be able to open your address, so set up one of the two ways above first.
4. **Make a plugin.** In the group, `@` a Bot and say "make a workout check-in, once a day for each of us". When you like the preview, choose Add to chat (添加到聊天).

No computer with an AI program? For step 1, enter a key under Me → Model APIs (我 → 模型 API) instead. Any API compatible with OpenAI or Anthropic works. Such a Bot can chat, look at pictures and make plugins, but it cannot work on a computer.

## Data and security

**Your chats are stored on the server you deploy, and are not sent to the author.** Chats are not end-to-end encrypted, and the administrator of the server can read all of them, so tell the people you invite. What you send to a Bot goes to the model service it uses. Keys for model APIs and MCP servers are stored encrypted.

**A Bot that may run commands can reach the files on that computer.** If you turn on "Let group members operate the computer" (允许群成员操作电脑), so can the members of that group. Turn it on only for people you trust.

While it is off, a Bot working for other members runs in a sandbox. It can only read its working folder for this group, not your other files or your logins. The sandbox is currently available on Windows only, for Claude Code, Codex and Antigravity. Where there is no sandbox and the program cannot be restricted either, the Bot is marked as unsupported (暂不支持) and other members cannot use it.

## Current state

This is 1.0, the first public version, and it has rough edges. Before you start:

- The interface is in Chinese only.
- Computers that run Bots need Windows or Linux; macOS is not supported yet. Chatting from a Mac works fine in the browser.
- There is no separate phone app. Open it in the browser and add it to the home screen. Android browsers usually get no notifications on networks in mainland China.
- A group can have up to 20 people and 12 Bots.
- There are no voice or video calls.

If something goes wrong, please open an issue with your system, what you did and what you saw. English is fine. Hide chat contents and addresses in screenshots first.

## FAQ

**Do I need a server and a domain?**

No. It can run on a computer at home, with phones and family connecting through Tailscale. That computer has to stay on.

**What does it cost?**

Fanstar is free and does not include any models. Bots use your own AI program accounts or model APIs, and those providers charge you.

**Do Bots work while my computer is off?**

Bots on a model API do. Bots that use AI programs on that computer don't, but messages are kept. If it was offline for more than an hour, you are asked whether they should still be handled.

**When someone `@`s my Bot in a group, whose quota is used?**

Yours. Some providers do not allow a subscription to be shared and may restrict the account, so check their terms first.

**Why can't I sign in from my phone over `http://`?**

Signing in, notifications and voice recording all need HTTPS. Without a domain, Tailscale can give you an HTTPS address.

**Will I lose my chats when I upgrade or change computers?**

No, they are on the server. Make a [backup](docs/self-host.md#4-升级备份恢复) before upgrading. Keep `FAN_SECRET_KEY` from your `.env` safe: without it, saved model keys can no longer be read.

## Contributing

The server and the computer client are written in Rust, the web pages in React, and the database is PostgreSQL. See [CONTRIBUTING.md](CONTRIBUTING.md) for the code structure, running it locally and testing, and [docs/api.md](docs/api.md) for the API (both in Chinese).

## License

[AGPL-3.0](LICENSE). You are free to use, change and host it, commercially too. If you distribute a modified version or offer it to others over a network, you have to provide its source code under the same license.

If you don't want to publish your changes, a commercial license is available; please ask in Issues. Third-party components are listed in [docs/licenses.md](docs/licenses.md).
