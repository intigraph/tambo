#!/bin/sh
set -eu

tag=${1:?usage: check-release-assets.sh <vVERSION> <directory>}
directory=${2:?usage: check-release-assets.sh <vVERSION> <directory>}
package_version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)
test "$tag" = "v$package_version" || {
    printf '%s\n' "tag $tag does not match Cargo.toml version v$package_version" >&2
    exit 1
}

found=0
for archive in "$directory"/tambo-"$tag"-*.tar.gz "$directory"/caboodle-"$tag"-*.tar.gz; do
    test -f "$archive" || continue
    checksum="$archive.sha256"
    test -f "$checksum"
    tar -tzf "$archive" | grep -qx 'tambo'
    tar -tzf "$archive" | grep -qx 'caboodle'
    expected_name=$(basename "$archive")
    recorded_name=$(awk '{print $2}' "$checksum")
    test "$recorded_name" = "$expected_name" || {
        printf '%s\n' "checksum names $recorded_name, expected $expected_name" >&2
        exit 1
    }
    (cd "$directory" && sha256sum -c "$(basename "$checksum")")
    found=$((found + 1))
done
test "$found" -gt 0 || {
    printf '%s\n' "no release archives found for $tag" >&2
    exit 1
}
for target in ${TAMBO_EXPECT_TARGETS:-${CABOODLE_EXPECT_TARGETS:-}}; do
    for prefix in tambo caboodle; do
    test -f "$directory/$prefix-$tag-$target.tar.gz" || {
        printf '%s\n' "missing release archive for supported target $target" >&2
        exit 1
    }
    test -f "$directory/$prefix-$tag-$target.tar.gz.sha256" || {
        printf '%s\n' "missing checksum for supported target $target" >&2
        exit 1
    }
    done
done
printf '%s\n' "release metadata: $found archive(s) verified for $tag"

if [ "${TAMBO_EXPECT_JOB_RUNTIME:-0}" = 1 ]; then
    runtime=macos-arm64-job-runtime.tar.gz
    test -f "$directory/$runtime"
    test "$(awk '{print $2}' "$directory/$runtime.sha256")" = "$runtime"
    (cd "$directory" && sha256sum -c "$runtime.sha256")
    pin=$(python3 -c 'import json; print(json.load(open("docs/operator-packets/e579/runtime/artifact.json"))["manifest_sha256"])')
    actual=$(tar -xOf "$directory/$runtime" macos-arm64-job-runtime/manifest.json | sha256sum | awk '{print $1}')
    test "$actual" = "$pin"
    echo "pinned macOS job runtime release asset verified"
fi

# An independent review adds the Linux pins; a build never pins itself. Without
# that file a Linux runtime refuses, whether or not this release expects one.
linux_runtime=linux-x86_64-job-runtime.tar.gz
if [ "${TAMBO_EXPECT_LINUX_JOB_RUNTIME:-0}" = 1 ] || [ -e "$directory/$linux_runtime" ]; then
    reviewed=docs/operator-packets/linux-job-runtime/artifact.json
    test -f "$reviewed" || {
        printf '%s\n' "no independently reviewed Linux job runtime pins in $reviewed" >&2
        exit 1
    }
    test -f "$directory/$linux_runtime" || {
        printf '%s\n' "missing expected $linux_runtime" >&2
        exit 1
    }
    test "$(awk '{print $2}' "$directory/$linux_runtime.sha256")" = "$linux_runtime"
    (cd "$directory" && sha256sum -c "$linux_runtime.sha256")
    pins=$(python3 -c 'import json, sys; p = json.load(open(sys.argv[1])); print(p["archive_sha256"], p["manifest_sha256"])' "$reviewed")
    python3 "$(dirname "$0")/verify-linux-job-runtime.py" archive "$directory/$linux_runtime" \
        --archive-sha256 "${pins% *}" --manifest-sha256 "${pins#* }"
fi
