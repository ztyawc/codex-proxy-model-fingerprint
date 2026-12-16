#!/usr/bin/env bash
set -euo pipefail
out=${1:?output directory required}
archive=${LMFPD_DATA_TGZ:-"$out/lmfpd-data.tgz"}
if [[ -z ${LMFPD_DATA_TGZ:-} ]]; then
  curl --fail --show-error --silent --location --retry 3 \
    https://registry.npmjs.org/lmfpd-data/-/lmfpd-data-0.0.1797250107772.tgz -o "$archive"
fi
echo "e564b7051689c6fa1b84f785a2556cfd6f93a884bd16bb5b8b2f8d529b7e77f3  $archive" | sha256sum -c -
tar -xOzf "$archive" package/LICENSE | cmp - "$(dirname "$0")/LICENSE-lmfpd-data"
tar -xOzf "$archive" package/bundle.json > "$out/bundle.json"
for i in 0 1; do
  tar -xOzf "$archive" "package/chunks/shared_detector.bin.106d899190d738af.$i.zst"
done > "$out/detector.zst"
