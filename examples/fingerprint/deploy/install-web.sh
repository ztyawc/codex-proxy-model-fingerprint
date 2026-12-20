#!/usr/bin/env bash
# 从现有部署目录执行，仅切换管理端挂载，不覆盖旧版本文件。
set -euo pipefail
host=3.67.0
service=codex-proxy-rs
image=ghcr.io/zyycn/codex-proxy-rs:$host
web=fingerprint-web-$host
overlay=compose.fingerprint-$host.yaml
archive=$web.tar.gz
fail() { echo "$*" >&2; exit 1; }

[[ -f compose.yaml && -f config.yaml ]] || fail "请在包含 compose.yaml 与 config.yaml 的 CPR 部署目录执行。"
cid=$(docker compose -f compose.yaml ps -q "$service")
[[ -n $cid && $cid != *$'\n'* ]] || fail "未找到唯一运行中的网关容器。"
actual=$(docker exec "$cid" /app/bin/codex-proxy-rs --version)
[[ $actual == "$host" ]] || fail "当前网关为 $actual，此管理端只适用于 $host。"
if [[ ${1:-} == --rollback ]]; then
  files=(-f compose.yaml)
  export CPR_IMAGE="$image"
else
  [[ $# == 0 ]] || fail "只支持无参数安装或 --rollback 恢复原版页面。"
  [[ -f $archive && -f $archive.sha256 ]] || fail "请把 $archive 和同名 .sha256 一起放在当前目录。"
  expected=$(awk 'NR==1 {print $1}' "$archive.sha256")
  [[ $expected =~ ^[a-f0-9]{64}$ ]] || fail "校验文件格式有误。"
  printf '%s  %s\n' "$expected" "$archive" | sha256sum -c -
  stage=$(mktemp -d ./.fingerprint-stage.XXXXXXXX)
  trap 'rm -r -- "$stage"' EXIT
  tar -xzf "$archive" -C "$stage" --no-same-owner "$web" "$overlay"
  [[ -s $stage/$web/index.html && -f $stage/$overlay ]] || fail "管理端文件不完整。"
  chmod -R a+rX "$stage/$web"
  # 同版重试可复用内容一致的文件，遇到不同内容先停止。
  for item in "$web" "$overlay"; do
    if [[ -e $item || -L $item ]]; then
      [[ ! -L $item ]] && diff -qr "$stage/$item" "$item" >/dev/null || fail "已有 $item 与安装包不一致，未覆盖。"
    else
      mv -T "$stage/$item" "$item"
    fi
  done
  files=(-f compose.yaml -f "$overlay")
fi
compose=(docker compose "${files[@]}")
"${compose[@]}" config -q
"${compose[@]}" config --images "$service" | grep -Fxq "$image" || fail "Compose 解析出的网关镜像与 $image 不一致，已停止。"
docker image inspect "$image" >/dev/null 2>&1 || docker pull "$image"
echo "将使用 $image 重建网关服务，正在处理的请求可能中断。"
"${compose[@]}" up -d --no-deps --no-build --pull never --wait --wait-timeout 180 "$service"
echo "网关已就绪。请强制刷新浏览器，确认插件版本与启用状态。"
