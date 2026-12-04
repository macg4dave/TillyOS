#!/bin/sh
set -eu

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/bin" "$root/checkout/tools"
cp tools/test-image.sh "$root/checkout/tools/"
cd "$root/checkout"
git init -q
git -c user.name=Test -c user.email=test@example.invalid commit -qm fixture --allow-empty --no-gpg-sign

cat >"$root/bin/docker" <<'EOF'
#!/bin/sh
set -eu
case "$1" in
    version)
        # The initial version query succeeds, then the engine stops responding.
        [ "${2:-}" = --format ]
        exit
        ;;
    build | rm) exit 0 ;;
    run)
        case "$3" in
            tillyos-test-packages) exit 0 ;;
            tillyos-test-image)
                for arg do
                    case "$arg" in OUTPUT=*) output=${arg#OUTPUT=} ;; esac
                done
                mkdir "$output"
                if [ "$BUILD_RESULT" = failed ]; then
                    exit 42
                fi
                if [ "$BUILD_RESULT" = success ]; then
                    # Keep the fake build running until the watcher reports the
                    # failure, with a bound so a missing warning fails the test.
                    timeout 5 sh -c '
                        until grep -Fq "WARNING: Docker is not responding" "$BUILD_LOG"; do
                            sleep 0.05
                        done
                    '
                fi
                cd "$output"
                image=tillyos-magneton-debian13-dvd-installer-arm64.img
                printf 'new image\n' >"$image"
                sha256sum "$image" >SHA256SUMS
                if [ "$BUILD_RESULT" = corrupt ]; then
                    printf 'corruption\n' >>"$image"
                fi
                exit 0
                ;;
        esac
        ;;
esac
exit 2
EOF
chmod +x "$root/bin/docker"
export PATH="$root/bin:$PATH"

output=build/images/tillyos-test
image=tillyos-magneton-debian13-dvd-installer-arm64.img
mkdir -p "$output" "$output-previous"
printf 'current image\n' >"$output/$image"
printf 'previous image\n' >"$output-previous/$image"

for result in failed corrupt; do
    if BUILD_RESULT=$result sh tools/test-image.sh >"$root/log" 2>&1; then
        cat "$root/log"
        echo "accepted a $result image build" >&2
        exit 1
    fi
    if [ "$result" = corrupt ]; then
        grep -Fq 'build checksums do not match' "$root/log"
    fi
    grep -Fxq 'current image' "$output/$image"
    grep -Fxq 'previous image' "$output-previous/$image"
done

# The fake Docker process reads the live build log to wait for the warning.
# shellcheck disable=SC2094
if ! (
    export BUILD_RESULT=success BUILD_LOG="$root/log" HEARTBEAT=0.05
    sh tools/test-image.sh
) >"$root/log" 2>&1; then
    cat "$root/log"
    exit 1
fi
grep -Fxq 'new image' "$output/$image"
grep -Fxq 'current image' "$output-previous/$image"
test -s "$output/SOURCE"
