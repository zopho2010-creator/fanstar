#!/bin/sh
# 繁星 Linux 电脑端安装脚本（H10）。可重复运行以升级；不要求 root 权限。
# 用法：
#   curl -fsSL https://<gateway>/install.sh | sh
#   curl -fsSL https://<gateway>/install.sh | sh -s -- --url https://<gateway> --dir ~/.local/share/fan
#   curl -fsSL https://<gateway>/install.sh | sh -s -- --no-service --skip-pair
set -eu

DEFAULT_ORIGIN='{{origin}}'
SUM_FAN_HOST=''
SUM_FAN_WATCH=''
SUM_PACKAGE_JSON=''
SUM_PACKAGE_LOCK_JSON=''
# {{sums}}

ORIGIN=''
INSTALL_DIR=''
DATA_DIR=''
MACHINE_NAME=''
PAIR_CODE=''
NO_PAGE=0
NO_SERVICE=0
SKIP_PAIR=0
TMP_DIR=''

usage() {
    cat <<'EOF'
繁星 Linux 电脑端安装脚本

选项：
  --url, --server URL   指定网关地址（除本机外必须使用 https://）
  --pair CODE           预留配对码参数（当前 fan-host pair 会生成本机配对码供网页批准）
  --dir DIR             安装目录（非 root 默认 ~/.local/share/fan，root 默认 /opt/fan）
  --data DIR            数据与凭据目录（默认 ${XDG_DATA_HOME:-~/.local/share}/fan-host）
  --name NAME           指定在网页中显示的电脑名称
  --no-page             配对时不尝试打开浏览器
  --no-service          不创建或启动 systemd 用户服务
  --skip-pair           仅安装程序，稍后手动执行 fan-host pair
  -h, --help            显示此帮助
EOF
}

say() {
    printf '%s\n' "$*"
}

fail() {
    printf '错误：%s\n' "$*" >&2
    exit 1
}

cleanup() {
    if [ -n "$TMP_DIR" ] && [ -d "$TMP_DIR" ]; then
        rm -rf "$TMP_DIR"
    fi
}
trap cleanup EXIT INT TERM

need_arg() {
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
        fail "选项 $1 缺少参数值"
    fi
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --url|--server)
            need_arg "$@"
            ORIGIN="$2"
            shift 2
            ;;
        --pair)
            need_arg "$@"
            PAIR_CODE="$2"
            shift 2
            ;;
        --dir)
            need_arg "$@"
            INSTALL_DIR="$2"
            shift 2
            ;;
        --data)
            need_arg "$@"
            DATA_DIR="$2"
            shift 2
            ;;
        --name)
            need_arg "$@"
            MACHINE_NAME="$2"
            shift 2
            ;;
        --no-page)
            NO_PAGE=1
            shift
            ;;
        --no-service)
            NO_SERVICE=1
            shift
            ;;
        --skip-pair)
            SKIP_PAIR=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            fail "未知选项：$1（使用 --help 查看用法）"
            ;;
    esac
done

# 仅支持 Linux x86_64 / aarch64
OS=$(uname -s 2>/dev/null || printf 'unknown')
case "$OS" in
    Linux) ;;
    *) fail "此脚本仅支持 Linux（当前系统：$OS）" ;;
esac

RAW_ARCH=$(uname -m 2>/dev/null || printf 'unknown')
case "$RAW_ARCH" in
    x86_64|amd64) ARCH='x86_64' ;;
    aarch64|arm64) ARCH='aarch64' ;;
    *) fail "暂不支持此 CPU 架构：$RAW_ARCH（仅支持 x86_64 / aarch64）" ;;
esac

# 解析网关地址
if [ -z "$ORIGIN" ]; then
    ORIGIN="$DEFAULT_ORIGIN"
fi
case "$ORIGIN" in
    ''|'{{'*) # 直接从仓库里运行时，网址还没有填进来
        fail "请通过网关下载运行：curl -fsSL https://<网关地址>/install.sh | sh，或传入 --url"
        ;;
esac
ORIGIN=${ORIGIN%/}
case "$ORIGIN" in
    https://*) ;;
    http://127.0.0.1|http://127.0.0.1:*|http://localhost|http://localhost:*|'http://[::1]'|'http://[::1]:'*) ;;
    *) fail "网关地址必须使用 https://（仅本机允许 http://）：$ORIGIN" ;;
esac

# 校验网关注入的 SHA-256 哈希
check_sum_var() {
    case "$2" in
        [0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f][0-9a-f]*)
            [ "${#2}" -eq 64 ] || fail "缺少有效的 SHA-256 校验值（$1），请从网关 /install.sh 获取脚本"
            ;;
        *)
            fail "缺少有效的 SHA-256 校验值（$1），请从网关 /install.sh 获取脚本"
            ;;
    esac
}
check_sum_var "fan-host" "$SUM_FAN_HOST"
check_sum_var "fan-watch" "$SUM_FAN_WATCH"
check_sum_var "package.json" "$SUM_PACKAGE_JSON"
check_sum_var "package-lock.json" "$SUM_PACKAGE_LOCK_JSON"

if [ -n "$PAIR_CODE" ]; then
    case "$PAIR_CODE" in
        *[!A-Za-z0-9-]*) fail "配对码格式不正确：$PAIR_CODE" ;;
    esac
    say "提示：当前 fan-host pair 会生成本机配对码并在繁星网页中批准；传入的 --pair 参数暂不会自动提交。"
fi

# 检查下载与哈希工具
if command -v curl >/dev/null 2>&1; then
    DOWNLOADER='curl'
elif command -v wget >/dev/null 2>&1; then
    DOWNLOADER='wget'
else
    fail "需要 curl 或 wget 来下载程序"
fi

if command -v sha256sum >/dev/null 2>&1; then
    HASHER='sha256sum'
elif command -v openssl >/dev/null 2>&1; then
    HASHER='openssl'
else
    fail "需要 sha256sum 或 openssl 来校验文件完整性"
fi

download_file() {
    url="$1"
    dest="$2"
    if [ "$DOWNLOADER" = 'curl' ]; then
        curl -fsSL --retry 2 --connect-timeout 15 -o "$dest" "$url"
    else
        wget -q -T 30 -O "$dest" "$url"
    fi
}

file_sha256() {
    if [ "$HASHER" = 'sha256sum' ]; then
        sha256sum "$1" | awk '{print tolower($1)}'
    else
        openssl dgst -sha256 "$1" | awk '{print tolower($NF)}'
    fi
}

verify_download() {
    name="$1"
    expected="$2"
    dest="$TMP_DIR/$name"
    download_file "$ORIGIN/install/$name" "$dest" || fail "下载 $name 失败（$ORIGIN/install/$name）"
    actual=$(file_sha256 "$dest")
    if [ "$actual" != "$expected" ]; then
        fail "$name SHA-256 校验失败（期望 $expected，实际 $actual），已中止安装"
    fi
}

# 选择安装目录与数据目录（不要求 root）
USER_HOME="${HOME:-}"
[ -n "$USER_HOME" ] || fail "未设置 HOME 环境变量"

if [ -z "$INSTALL_DIR" ]; then
    if [ "$(id -u)" -eq 0 ]; then
        INSTALL_DIR='/opt/fan'
    else
        INSTALL_DIR="$USER_HOME/.local/share/fan"
    fi
fi
if [ -z "$DATA_DIR" ]; then
    DATA_DIR="${XDG_DATA_HOME:-$USER_HOME/.local/share}/fan-host"
fi

BIN_DIR="$INSTALL_DIR/bin"
ADAPTERS_DIR="$BIN_DIR/adapters"
CONFIG_HOME="${XDG_CONFIG_HOME:-$USER_HOME/.config}"
UNIT_DIR="$CONFIG_HOME/systemd/user"
UNIT_FILE="$UNIT_DIR/fan-host.service"

say "正在为 Linux ($ARCH) 下载繁星电脑端…"
TMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/fan-install.XXXXXX")
chmod 700 "$TMP_DIR"

verify_download "fan-host" "$SUM_FAN_HOST"
verify_download "fan-watch" "$SUM_FAN_WATCH"
verify_download "package.json" "$SUM_PACKAGE_JSON"
verify_download "package-lock.json" "$SUM_PACKAGE_LOCK_JSON"

# 服务器只提供一种架构的程序；装错了只会得到难懂的“Exec format error”。
case "$(od -An -tx1 -j18 -N1 "$TMP_DIR/fan-host" | tr -d ' ')" in
    3e) OFFERED='x86_64' ;;
    b7) OFFERED='aarch64' ;;
    *) OFFERED='' ;;
esac
if [ -n "$OFFERED" ] && [ "$OFFERED" != "$ARCH" ]; then
    fail "服务器提供的是 $OFFERED 版，这台电脑是 $ARCH，请让管理员提供对应的程序"
fi

# 检查目标目录可写性（避免无提示权限报错）
mkdir -p "$BIN_DIR" "$ADAPTERS_DIR" "$DATA_DIR" 2>/dev/null || fail "无法创建目录（$BIN_DIR 或 $DATA_DIR），请使用 --dir 指定可写目录"
chmod 755 "$BIN_DIR" "$ADAPTERS_DIR"
chmod 700 "$DATA_DIR"
for secret_file in "$DATA_DIR/config.json" "$DATA_DIR/credential"; do
    if [ -f "$secret_file" ]; then
        chmod 600 "$secret_file"
    fi
done

# 仅停止当前安装目录下的旧进程
has_systemd_user() {
    command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1
}

stop_dir_processes() {
    if has_systemd_user && systemctl --user is-active --quiet fan-host.service 2>/dev/null; then
        systemctl --user stop fan-host.service >/dev/null 2>&1 || true
    fi
    for proc_dir in /proc/[0-9]*; do
        [ -L "$proc_dir/exe" ] || continue
        exe_path=$(readlink "$proc_dir/exe" 2>/dev/null || true)
        case "$exe_path" in
            "$BIN_DIR/fan-watch"|"$BIN_DIR/fan-host"|"$BIN_DIR/fan-watch (deleted)"|"$BIN_DIR/fan-host (deleted)")
                pid=${proc_dir#/proc/}
                kill -TERM "$pid" 2>/dev/null || true
                ;;
        esac
    done
    sleep 1
    for proc_dir in /proc/[0-9]*; do
        [ -L "$proc_dir/exe" ] || continue
        exe_path=$(readlink "$proc_dir/exe" 2>/dev/null || true)
        case "$exe_path" in
            "$BIN_DIR/fan-watch"|"$BIN_DIR/fan-host")
                pid=${proc_dir#/proc/}
                kill -KILL "$pid" 2>/dev/null || true
                ;;
        esac
    done
}

stop_dir_processes

# 安装二进制并设置权限
install_bin() {
    name="$1"
    cp "$TMP_DIR/$name" "$BIN_DIR/.$name.new"
    chmod 755 "$BIN_DIR/.$name.new"
    mv -f "$BIN_DIR/.$name.new" "$BIN_DIR/$name"
}
install_bin "fan-host"
install_bin "fan-watch"

# 安装适配器锁定依赖（如存在 npm）
LOCK_FILE="$ADAPTERS_DIR/package-lock.json"
READY_FILE="$ADAPTERS_DIR/ready"
NEED_ADAPTERS=1
if [ -f "$READY_FILE" ] && [ -f "$LOCK_FILE" ] && [ "$(file_sha256 "$LOCK_FILE")" = "$SUM_PACKAGE_LOCK_JSON" ]; then
    NEED_ADAPTERS=0
fi

if [ "$NEED_ADAPTERS" -eq 1 ]; then
    rm -f "$READY_FILE"
    cp "$TMP_DIR/package.json" "$ADAPTERS_DIR/package.json"
    cp "$TMP_DIR/package-lock.json" "$ADAPTERS_DIR/package-lock.json"
    chmod 644 "$ADAPTERS_DIR/package.json" "$ADAPTERS_DIR/package-lock.json"
    if command -v npm >/dev/null 2>&1; then
        say "正在安装连接程序…"
        if (cd "$ADAPTERS_DIR" && npm ci --omit=dev --omit=optional --ignore-scripts --no-audit --no-fund --loglevel=error >/dev/null 2>&1); then
            : > "$READY_FILE"
            chmod 644 "$READY_FILE"
        else
            say "警告：连接程序未安装成功，部分程序暂时不可用。联网后重新运行此脚本即可。"
        fi
    else
        say "提示：未找到 Node.js，部分 AI 程序需要它。装好 Node.js 后，请重新运行安装命令。"
    fi
fi

# 生成卸载脚本（保留 Bot 工作目录）
UNINSTALL="$INSTALL_DIR/uninstall.sh"
cat > "$UNINSTALL" <<EOF
#!/bin/sh
set -eu
BIN_DIR='$BIN_DIR'
UNIT_FILE='$UNIT_FILE'
if command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; then
    systemctl --user disable --now fan-host.service >/dev/null 2>&1 || true
    rm -f "\$UNIT_FILE"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
fi
for proc_dir in /proc/[0-9]*; do
    [ -L "\$proc_dir/exe" ] || continue
    exe_path=\$(readlink "\$proc_dir/exe" 2>/dev/null || true)
    case "\$exe_path" in
        "\$BIN_DIR/fan-watch"|"\$BIN_DIR/fan-host"|"\$BIN_DIR/fan-watch (deleted)"|"\$BIN_DIR/fan-host (deleted)")
            kill -TERM "\${proc_dir#/proc/}" 2>/dev/null || true
            ;;
    esac
done
rm -rf "\$BIN_DIR"
printf '%s\n' '已卸载繁星电脑端。Bot 工作目录与凭据目录已保留。'
EOF
chmod 755 "$UNINSTALL"

# 配对
if [ "$SKIP_PAIR" -eq 0 ]; then
    set -- pair --server "$ORIGIN" --data "$DATA_DIR"
    if [ -n "$MACHINE_NAME" ]; then
        set -- "$@" --name "$MACHINE_NAME"
    fi
    if [ "$NO_PAGE" -eq 1 ] || { [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; }; then
        set -- "$@" --no-page
    fi
    "$BIN_DIR/fan-host" "$@" </dev/null || fail "配对未完成，可稍后运行：$BIN_DIR/fan-host pair --server $ORIGIN --data $DATA_DIR --no-page"
    for secret_file in "$DATA_DIR/config.json" "$DATA_DIR/credential"; do
        if [ -f "$secret_file" ]; then
            chmod 600 "$secret_file"
        fi
    done
else
    say "已跳过配对。稍后请运行：$BIN_DIR/fan-host pair --server $ORIGIN --data $DATA_DIR --no-page"
fi

# 创建 systemd 用户服务或输出兜底启动命令
if [ "$NO_SERVICE" -eq 0 ]; then
    # 服务不读 shell 的配置。带上现在的 PATH，才找得到装在用户目录里的 AI 程序和 Node.js。
    SERVICE_PATH=$(printf '%s' "$PATH" | sed 's/[\\"]/\\&/g; s/%/%%/g')
    mkdir -p "$UNIT_DIR" 2>/dev/null || true
    if [ -d "$UNIT_DIR" ] && [ -w "$UNIT_DIR" ]; then
        cat > "$UNIT_FILE" <<EOF
[Unit]
Description=Fan Host Agent
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
Environment="PATH=$SERVICE_PATH"
ExecStart="$BIN_DIR/fan-watch" --data "$DATA_DIR"
Restart=on-failure
RestartSec=5
UMask=0077

[Install]
WantedBy=default.target
EOF
        chmod 644 "$UNIT_FILE"
    fi

    if has_systemd_user; then
        systemctl --user daemon-reload
        if [ "$SKIP_PAIR" -eq 0 ]; then
            systemctl --user enable --now fan-host.service
            say "已在后台启动，登录后自动运行。"
            if [ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null)" != 'yes' ]; then
                say "退出登录或断开 SSH 后会离线。要一直在线，请运行：loginctl enable-linger $(id -un)"
            fi
        else
            systemctl --user enable fan-host.service >/dev/null 2>&1 || true
            say "已生成 systemd 用户服务（$UNIT_FILE）。完成配对后执行：systemctl --user start fan-host.service"
        fi
    else
        START="nohup \"$BIN_DIR/fan-watch\" --data \"$DATA_DIR\" >/dev/null 2>&1 &"
        if [ "$SKIP_PAIR" -eq 0 ]; then
            nohup "$BIN_DIR/fan-watch" --data "$DATA_DIR" </dev/null >/dev/null 2>&1 &
            say "已在后台启动。这里没有可用的 systemd 用户服务，电脑重启后请运行："
        else
            say "这里没有可用的 systemd 用户服务。完成配对后请运行："
        fi
        say "  $START"
    fi
fi

say "安装完成：$BIN_DIR（卸载脚本：$UNINSTALL）"
