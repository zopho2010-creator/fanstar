# 用到的开源代码和许可证

繁星自己的代码按 [AGPL-3.0](../LICENSE) 发布，另有商业授权。下面是用到的别人的代码，2026-12-31 按 `Cargo.lock`、`web/package-lock.json` 和 `host/adapters/package.json` 核对：都允许商用，也都能和 AGPL-3.0 放在一起。

| 部分 | 许可证 | 要注意的 |
|---|---|---|
| Rust 依赖 | MIT、Apache-2.0、ISC、BSD、Zlib、Unicode-3.0 等；有多种可选时取 MIT 或 Apache-2.0。直接用到的都在这些里：`ring` 是 Apache-2.0 和 ISC，`rustls` 是 Apache-2.0、ISC 或 MIT，`sysinfo`、`junction`、`h2`、`hyper`（含 `hyper-util`、`http-body-util`）、`zip` 是 MIT，`image`（缩小图片）是 MIT 或 Apache-2.0，读文档用的 `calamine`（Excel）、`quick-xml`（Word、PowerPoint）、`pdf-extract`（PDF）是 MIT，`encoding_rs` 是 Apache-2.0 或 MIT，再加 BSD-3-Clause | 发布时附上版权声明 |
| Rust 依赖里的 `cssparser`、`cssparser-macros`、`dtoa-short`、`selectors`、`option-ext` | MPL-2.0 | 没有改过。发布时写明来源；要是改了它们的文件，改动要公开 |
| 网页依赖，大部分（图标 lucide 是 ISC，拖动排序 `@dnd-kit` 是 MIT） | MIT、ISC、BSD、Apache-2.0、Unlicense、BlueOak-1.0.0 | 同上 |
| streamdown 和它的插件 | Apache-2.0 | |
| `qr`（画二维码和扫一扫） | MIT 或 Apache-2.0 | |
| docx-preview（查看 Word） | Apache-2.0 | 没有改过，画在单独的一块里，链接另外检查 |
| jszip（打开 Word、Excel 文件） | MIT 或 GPL-3.0，取 MIT | 没有改过 |
| numfmt（按 Excel 的格式写数字和日期） | MIT | 没有改过 |
| pdfjs-dist（在页面里显示 PDF，带字符表和备用字体） | Apache-2.0；备用字体是 BSD 式和 OFL | 没有改过，手机上用它自带的查看器（`pdf_viewer`）；网页构建时把它的 `cmaps`、`standard_fonts`、`wasm`、`iccs` 一起放进去 |
| dompurify | MPL-2.0 或 Apache-2.0，取 Apache-2.0 | |
| elkjs（mermaid 画图用） | EPL-2.0 或 GPL-3.0 以上，二选一 | 开源版取 GPL-3.0，商业授权的版本取 EPL-2.0。没有改过；要是改了它的文件，改动要公开 |
| lightningcss（只在编译时用） | MPL-2.0 | 不随产品发布 |
| khroma | MIT（包信息里没写，许可证文件里有） | |
| `@agentclientprotocol/claude-agent-acp` | Apache-2.0 | 安装时由用户的电脑从 npm 下载 |
| `@agentclientprotocol/codex-acp` | Apache-2.0 | 安装时由用户的电脑从 npm 下载 |
| 它依赖的 `@anthropic-ai/claude-agent-sdk` | Anthropic 自己的条款 | 我们不转发，由 npm 直接下载 |
| Windows 客户端的窗口、网页和图标：`tao`、`wry`、`tray-icon`、`muda`、`webview2-com`（Tauri 的核心库），调用系统功能的 `windows`（微软） | Apache-2.0 或 MIT；`tao` 只有 Apache-2.0 | 没有用 Tauri 本身 |
| `WebView2Loader.dll` | 微软 WebView2 SDK 的条款（BSD 式），允许随程序分发 | 随客户端发布，附上版权声明 |
| NSIS（制作安装包） | zlib/libpng，压缩部分是 CPL-1.0（带例外，不影响做出的安装包） | 只有它的安装程序外壳随产品发布 |
| PostgreSQL（Windows 服务器程序包里带一份精简的，只留运行、备份和恢复用的程序） | PostgreSQL License；一起带的 OpenSSL、ICU、zlib、lz4、zstd、libxml2、libxslt、curl 是 Apache-2.0、Unicode-3.0、zlib、BSD、MIT、curl，`libiconv`、`libintl` 是 LGPL-2.1，作为单独的 DLL 随带 | 原文和来源在 [server/licenses](../server/licenses/README.md)，打包时一起放进去；LGPL 的两个 DLL 没有改过，可以由用户替换 |
| 微软 VC++ 运行库（`vcruntime140.dll` 等三个，PostgreSQL 要用） | 微软可再发行组件条款 | 放在程序旁边一起分发。公开发布前改成从 Visual Studio 的可再发行目录取 |

许可证全文随程序一起发布：网页的在 `licenses.md`（`https://你的网址/licenses.md`），Windows 程序的在安装文件夹的 `licenses` 里，打包时自动收集。

开发工具：Rust 1.101.0（MIT 或 Apache-2.0）。

以后加依赖：先看许可证，AGPL、GPL 和没有许可证的都不用；再把这里更新。
