# 随 Windows 程序一起分发的现成组件

打包时，这个文件夹里的许可证原文会放进安装包和服务器程序包。组件都没有改过。

| 组件 | 版本 | 许可证 | 源代码 |
|---|---|---|---|
| WebView2Loader | 随 `webview2-com-sys` | [webview2.txt](webview2.txt) | 只有微软提供的程序 |
| PostgreSQL | 18.7 | [postgresql.txt](postgresql.txt) | https://www.postgresql.org/ftp/source/ |
| OpenSSL | 3.5.10 | [openssl.txt](openssl.txt) | https://openssl-library.org/source/ |
| ICU | 77.1 | [icu.txt](icu.txt) | https://github.com/unicode-org/icu/releases |
| zlib | 1.3 以上 | [zlib.txt](zlib.txt) | https://zlib.net |
| LZ4 | 1.11.1 | [lz4.txt](lz4.txt) | https://github.com/lz4/lz4/releases |
| Zstandard | 1.6.0 | [zstd.txt](zstd.txt) | https://github.com/facebook/zstd/releases |
| libxml2 | 2.15.4 | [libxml2.txt](libxml2.txt) | https://download.gnome.org/sources/libxml2/ |
| libxslt | 1.1 | [libxslt.txt](libxslt.txt) | https://download.gnome.org/sources/libxslt/ |
| curl | 8.24.0 | [curl.txt](curl.txt) | https://curl.se/download.html |
| libiconv（`libiconv-2.dll`） | 1.19 | [lgpl-2.1.txt](lgpl-2.1.txt) | https://ftp.gnu.org/gnu/libiconv/ |
| gettext 的 libintl（`libintl-9.dll`） | 0.19.8 | [lgpl-2.1.txt](lgpl-2.1.txt) | https://ftp.gnu.org/gnu/gettext/ |

最后两个是单独的 DLL，可以换成你自己编译的版本。微软 VC++ 运行库按微软的可再发行组件条款附带。
