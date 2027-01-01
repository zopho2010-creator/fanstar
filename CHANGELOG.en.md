# What's new

[简体中文](CHANGELOG.md) · English

What each update adds and fixes, newest first. See the [deployment guide](docs/self-host.md#4-升级备份恢复) (Chinese) for how to upgrade, and make a backup first.

## 2027-01-01

**New**

- **A Windows computer can be the server, without Docker.** Download the installer from [Releases](https://github.com/zopho2010-creator/fanstar/releases/latest), choose “把这台电脑当服务器” (use this computer as the server) when it first opens, and follow the steps. Phones connect through Tailscale.
- **Word and Excel files open right away.** Open a `.docx` or `.xlsx` file to read it, with no download. On a phone it fills the screen; pinch or double-tap to enlarge. In Excel you can switch between sheets. Files can only be read, not edited. Charts and pictures in Excel are not shown, and complex Word layouts may differ from the original.
- **See which memories a Bot saved.** When a task saved something, its card says so (保存了 2 条记忆, "saved 2 memories"); in ordinary chats it is below the reply. Open it to read them and delete any that are wrong. Only the Bot's owner sees this.
- **See when the context was shortened.** When a program shortens it during a task, the card gets a line each time. When it happens between tasks, the chat gets a notice. Both show the size before and after, such as "235K → 43K".
- **New step details.** Open a command to see what it was for, the whole command and its output, each to copy or unfold. The context usage now has a colour for each part and shows how much is left.

**Improved and fixed**

- Pictures open right away with a preview while the original loads, instead of waiting for all of them.
- Pages that load slowly now say so, and when something cannot be loaded you see why and can try again, instead of an empty page. This covers plugins, search, stickers, signed-in devices, the admin pages and more.
- Anything that takes longer than about half a second now shows that it is still going on.
- After a server update, opening a picture in a page that was not reloaded now asks you to reload instead of doing nothing.
- Swiping through several pictures now stays on the next one instead of jumping back.
- A background task takes up one line in the chat instead of its whole command. Open it to see all of the command.
- The installer and program files of the Windows client are now called `fanstar`. Installed clients rename themselves after the update and keep their shortcuts and autostart; nothing needs to be installed again.
- Less quota used: within a conversation, memories are sent to the program once instead of with every message, and a change to a group's tasks no longer makes the program start over.
- The limit you set for shortening the context is now passed on to programs that shorten it by themselves, so the two no longer work with different numbers.
- Conversations are found faster when there are many chats, and very large new files are no longer read in full when showing changes.

**If you host it yourself**

- The database is updated at start. Afterwards you cannot simply go back to the old version; restore a backup instead.
- The program on your computers is updated too, by itself, once no task is running. Until then, the notices about the context and the full step details may be missing.
- Without Docker, build the computer programs for Linux and Windows again, see [Operations](docs/ops.md) (Chinese).

## 2026-12-31

**New**

- **Several messages forwarded as one.** Forward a selection and it takes up a single message, a chat record (聊天记录). Open it to see who said what and when, with all pictures and files. Any message inside can be forwarded on its own, and a Bot you forward it to can read all of it.
- **A quicker way to a new topic.** Double-click a Bot in the chat list, or right-click or long-press it and choose New topic (新话题).
- **Folder and branch tree.** In a private chat with your Bot, open the icon at the top right and choose Folder (目录). For a Git repository it shows where each topic's branch started and whether it was merged; open a branch to see its changes. For any other folder it lists the contents, and everything in the list opens: folders, files, and the branches and changes of repositories inside. Each topic can use a folder of its own.
- **Background tasks are visible.** Tasks still running after a Bot has answered are listed below its reply with their name and running time. Only Claude Code supports this so far.
- **New steps for adding a computer.** Windows, Mac and Linux each have their own, on the download page too. A Mac cannot be connected yet, but you can chat in its browser.
- **Bots work together better in groups.** A Bot can look back through the chat and search it. When another Bot calls it while it is working, it sees the message at once if its program accepts messages midway; otherwise it reads it when it is done.

**Improved and fixed**

- Bots in a group no longer miss what others said. A coordinator could sum up without seeing the result of a Bot that had finished earlier.
- A new blank topic uses the folder set for the Bot, not the folder of the topic it was opened from.
- A picture opened from a popup is no longer hidden behind it.
- When the working folder is not a Git repository, the private chat no longer keeps saying so. It is stated under Folder instead.
- The Linux install script explains what to do when there is no background service or no Node.js.

**If you run your own server**

- The database is updated at startup. You cannot simply go back to the old version afterwards; restore a backup instead.
- The program on your computers has an update too. It installs itself when no task is running. Until then, features such as background tasks and the branch tree are not available.
- Without Docker, rebuild the computer programs for both Linux and Windows, see [docs/ops.md](docs/ops.md) (Chinese).

## 1.0.0

The first version. See the [README](README.en.md) for what it does.
