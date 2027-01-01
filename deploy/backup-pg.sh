#!/usr/bin/env bash
# PostgreSQL 一致性快照备份脚本（仅写入指定本地目录，不在 VPS 留存备份）。
# 不含任何硬编码密码：请通过 FAN_DATABASE_URL / DATABASE_URL / --db-url 或 PG* + .pgpass 提供凭据。
#
# 用法：
#   FAN_DATABASE_URL='postgresql://...' ./deploy/backup-pg.sh /path/to/local/backups
#   ./deploy/backup-pg.sh --dir /path/to/local/backups --keep 14
set -euo pipefail
umask 077

BACKUP_DIR=''
KEEP_DAYS=14
DB_URL="${FAN_DATABASE_URL:-${DATABASE_URL:-}}"
TMP_FILE=''

usage() {
    cat <<'EOF'
用法：backup-pg.sh [--dir DIR] [--keep DAYS] [--db-url URL] [DIR]

说明：
  - 使用 pg_dump 自定义格式（MVCC 一致性快照），随后执行 pg_restore --list 完整性检查
  - 输出 fan-<UTC时间戳>.dump 与对应的 .sha256 校验文件
  - 不会硬编码密码；未传 --db-url 时读取 FAN_DATABASE_URL / DATABASE_URL 或 libpq 环境变量
  - 备份必须保存到本地目录，不要在 VPS 上长期留存备份
  - --keep DAYS 默认 14（传 0 表示不自动清理旧备份）
EOF
}

fail() {
    printf '错误：%s\n' "$*" >&2
    exit 1
}

cleanup() {
    if [[ -n "$TMP_FILE" && -e "$TMP_FILE" ]]; then
        rm -f "$TMP_FILE"
    fi
}
trap cleanup EXIT INT TERM

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dir)
            [[ $# -ge 2 && -n "$2" ]] || fail "--dir 缺少目录参数"
            BACKUP_DIR="$2"
            shift 2
            ;;
        --keep)
            [[ $# -ge 2 && -n "$2" ]] || fail "--keep 缺少天数参数"
            KEEP_DAYS="$2"
            shift 2
            ;;
        --db-url)
            [[ $# -ge 2 && -n "$2" ]] || fail "--db-url 缺少连接串参数"
            DB_URL="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        -*)
            fail "未知参数：$1（使用 --help 查看用法）"
            ;;
        *)
            if [[ -z "$BACKUP_DIR" ]]; then
                BACKUP_DIR="$1"
                shift
            else
                fail "多余的位置参数：$1"
            fi
            ;;
    esac
done

[[ -n "$BACKUP_DIR" ]] || fail "必须指定本地备份目录（例如：./deploy/backup-pg.sh /path/to/local/backups）"
[[ "$KEEP_DAYS" =~ ^[0-9]+$ ]] || fail "--keep 必须是非负整数：$KEEP_DAYS"

command -v pg_dump >/dev/null 2>&1 || fail "未找到 pg_dump（请安装 postgresql-client）"
command -v pg_restore >/dev/null 2>&1 || fail "未找到 pg_restore（请安装 postgresql-client）"

if command -v sha256sum >/dev/null 2>&1; then
    sha256_line() { sha256sum "$1"; }
elif command -v shasum >/dev/null 2>&1; then
    sha256_line() { shasum -a 256 "$1"; }
else
    fail "未找到 sha256sum 或 shasum"
fi

mkdir -p "$BACKUP_DIR"
chmod 700 "$BACKUP_DIR" 2>/dev/null || true

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
BASE_NAME="fan-${STAMP}.dump"
TARGET_FILE="${BACKUP_DIR%/}/${BASE_NAME}"
MANIFEST_FILE="${TARGET_FILE}.sha256"
TMP_FILE="${TARGET_FILE}.part"

if [[ -e "$TARGET_FILE" || -e "$MANIFEST_FILE" ]]; then
    fail "目标备份文件已存在：$TARGET_FILE"
fi

url_decode() {
    local s="${1//\\/\\\\}"
    printf '%b' "${s//%/\\x}"
}

DUMP_ARGS=(--format=custom --no-owner --no-privileges --file "$TMP_FILE")
SAFE_DB_URL="$DB_URL"
DUMP_PGPASSWORD=''
HAS_URL_PASSWORD=0
if [[ "$DB_URL" =~ ^(postgres(ql)?://)([^/@:]+):([^/@]*)@(.*)$ ]]; then
    DUMP_PGPASSWORD="$(url_decode "${BASH_REMATCH[4]}")"
    SAFE_DB_URL="${BASH_REMATCH[1]}${BASH_REMATCH[3]}@${BASH_REMATCH[5]}"
    HAS_URL_PASSWORD=1
fi
if [[ -n "$SAFE_DB_URL" ]]; then
    DUMP_ARGS+=("$SAFE_DB_URL")
fi

printf '正在生成一致性快照：%s\n' "$BASE_NAME"
if [[ "$HAS_URL_PASSWORD" -eq 1 ]]; then
    PGPASSWORD="$DUMP_PGPASSWORD" pg_dump "${DUMP_ARGS[@]}"
else
    pg_dump "${DUMP_ARGS[@]}"
fi

printf '正在校验归档完整性（pg_restore --list）…\n'
ENTRIES="$(pg_restore --list "$TMP_FILE" | grep -vc '^;' || true)"
[[ "$ENTRIES" -gt 0 ]] || fail "归档为空或不可读，已丢弃临时文件"

mv -f "$TMP_FILE" "$TARGET_FILE"
TMP_FILE=''
chmod 600 "$TARGET_FILE"

(cd "$BACKUP_DIR" && sha256_line "$BASE_NAME") > "$MANIFEST_FILE"
chmod 600 "$MANIFEST_FILE"

if [[ "$KEEP_DAYS" -gt 0 ]]; then
    find "$BACKUP_DIR" -maxdepth 1 -type f \( -name 'fan-*.dump' -o -name 'fan-*.dump.sha256' \) -mtime "+${KEEP_DAYS}" -delete
fi

SIZE="$(wc -c < "$TARGET_FILE" | tr -d ' ')"
printf '备份完成：%s（%s 字节，%s 个目录项）\n' "$TARGET_FILE" "$SIZE" "$ENTRIES"
printf '校验文件：%s\n' "$MANIFEST_FILE"
printf '提醒：加密主密钥（FAN_SECRET_KEY 或 FAN_DATA_DIR/secret.key）需单独安全备份，否则无法解密库内密钥。\n'
