#!/usr/bin/env bash
# PostgreSQL 备份恢复与完整性校验脚本。
# 不含任何硬编码密码：请通过 FAN_DATABASE_URL / DATABASE_URL / --db-url 或 PG* + .pgpass 提供凭据。
#
# 用法：
#   FAN_DATABASE_URL='postgresql://.../fan_drill' ./deploy/restore-pg.sh ./fan-20261225T000000Z.dump --clean --yes
set -euo pipefail

DUMP_FILE=''
MANIFEST_FILE=''
DB_URL="${FAN_DATABASE_URL:-${DATABASE_URL:-}}"
CLEAN=0
SKIP_CHECKSUM=0
ASSUME_YES=0

usage() {
    cat <<'EOF'
用法：restore-pg.sh <backup.dump> [--db-url URL] [--sha256 FILE] [--clean] [--skip-checksum] [--yes]

说明：
  - 先核对 SHA-256 校验文件（若存在 <backup.dump>.sha256 则自动校验）
  - 再执行 pg_restore --list 验证归档完整性
  - 使用 --single-transaction --exit-on-error 恢复，失败自动回滚
  - 定期演练请恢复到独立测试库，避免误覆盖正式库
EOF
}

fail() {
    printf '错误：%s\n' "$*" >&2
    exit 1
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --db-url)
            [[ $# -ge 2 && -n "$2" ]] || fail "--db-url 缺少连接串参数"
            DB_URL="$2"
            shift 2
            ;;
        --sha256)
            [[ $# -ge 2 && -n "$2" ]] || fail "--sha256 缺少校验文件路径"
            MANIFEST_FILE="$2"
            shift 2
            ;;
        --clean)
            CLEAN=1
            shift
            ;;
        --skip-checksum)
            SKIP_CHECKSUM=1
            shift
            ;;
        --yes|-y)
            ASSUME_YES=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        -*)
            fail "未知参数：$1（使用 --help 查看用法）"
            ;;
        *)
            if [[ -z "$DUMP_FILE" ]]; then
                DUMP_FILE="$1"
                shift
            else
                fail "多余的位置参数：$1"
            fi
            ;;
    esac
done

[[ -n "$DUMP_FILE" ]] || fail "必须指定要恢复的备份文件（使用 --help 查看用法）"
[[ -f "$DUMP_FILE" ]] || fail "找不到备份文件：$DUMP_FILE"

command -v pg_restore >/dev/null 2>&1 || fail "未找到 pg_restore（请安装 postgresql-client）"

# 1. 核对 SHA-256
if [[ "$SKIP_CHECKSUM" -eq 0 ]]; then
    if [[ -z "$MANIFEST_FILE" && -f "${DUMP_FILE}.sha256" ]]; then
        MANIFEST_FILE="${DUMP_FILE}.sha256"
    fi
    if [[ -n "$MANIFEST_FILE" ]]; then
        [[ -f "$MANIFEST_FILE" ]] || fail "找不到校验文件：$MANIFEST_FILE"
        EXPECTED="$(awk '{print tolower($1); exit}' "$MANIFEST_FILE")"
        [[ "$EXPECTED" =~ ^[0-9a-f]{64}$ ]] || fail "校验文件格式无效：$MANIFEST_FILE"
        if command -v sha256sum >/dev/null 2>&1; then
            ACTUAL="$(sha256sum "$DUMP_FILE" | awk '{print tolower($1)}')"
        elif command -v shasum >/dev/null 2>&1; then
            ACTUAL="$(shasum -a 256 "$DUMP_FILE" | awk '{print tolower($1)}')"
        else
            fail "未找到 sha256sum 或 shasum"
        fi
        [[ "$ACTUAL" == "$EXPECTED" ]] || fail "SHA-256 校验失败（期望 $EXPECTED，实际 $ACTUAL）"
        printf 'SHA-256 校验通过：%s\n' "$ACTUAL"
    else
        printf '警告：未找到 .sha256 校验文件，已跳过哈希校验（建议先确认本地副本哈希）。\n' >&2
    fi
fi

# 2. 校验归档目录完整性
printf '正在检查归档内容（pg_restore --list）…\n'
ENTRIES="$(pg_restore --list "$DUMP_FILE" | grep -vc '^;' || true)"
[[ "$ENTRIES" -gt 0 ]] || fail "归档为空或已损坏：$DUMP_FILE"
printf '归档有效（共 %s 个目录项）。\n' "$ENTRIES"

# 3. 确认恢复操作
if [[ "$ASSUME_YES" -eq 0 ]]; then
    printf '即将向目标数据库执行恢复操作（备份：%s）。确认继续？[y/N] ' "$DUMP_FILE"
    read -r REPLY
    case "$REPLY" in
        y|Y|yes|YES) ;;
        *) fail "已取消恢复" ;;
    esac
fi

url_decode() {
    local s="${1//\\/\\\\}"
    printf '%b' "${s//%/\\x}"
}

RESTORE_ARGS=(--format=custom --no-owner --no-privileges --single-transaction --exit-on-error)
if [[ "$CLEAN" -eq 1 ]]; then
    RESTORE_ARGS+=(--clean --if-exists)
fi
SAFE_DB_URL="$DB_URL"
RESTORE_PGPASSWORD=''
HAS_URL_PASSWORD=0
if [[ "$DB_URL" =~ ^(postgres(ql)?://)([^/@:]+):([^/@]*)@(.*)$ ]]; then
    RESTORE_PGPASSWORD="$(url_decode "${BASH_REMATCH[4]}")"
    SAFE_DB_URL="${BASH_REMATCH[1]}${BASH_REMATCH[3]}@${BASH_REMATCH[5]}"
    HAS_URL_PASSWORD=1
fi
if [[ -n "$SAFE_DB_URL" ]]; then
    RESTORE_ARGS+=(--dbname "$SAFE_DB_URL")
fi
RESTORE_ARGS+=("$DUMP_FILE")

printf '正在恢复数据库（单事务执行）…\n'
if [[ "$HAS_URL_PASSWORD" -eq 1 ]]; then
    PGPASSWORD="$RESTORE_PGPASSWORD" pg_restore "${RESTORE_ARGS[@]}"
else
    pg_restore "${RESTORE_ARGS[@]}"
fi
printf '恢复完成。请核对关键表行数、确认主密钥一致，并访问 /api/health 检查网关健康状态。\n'
