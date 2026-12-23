# justfile — the one definition of every gate. CI (.github/workflows/ci.yml)
# runs these recipes and holds no copy of any gate command. Its one other step,
# the musl cross-compile, is not a local gate.

set shell := ["bash", "-euo", "pipefail", "-c"]
# On Windows "bash" can resolve to the WSL stub; Git Bash ships sh.exe.
set windows-shell := ["sh", "-eu", "-c"]

# List recipes.
[private]
default:
    @just --list

# Reformat the connective tissue (prim) and Rust (cargo fmt) in place.
fmt:
    prim .
    cargo fmt --all

# Connective-tissue gate, no writes: prim formatting + floor lint.
check:
    prim fmt --check .
    prim lint .

# Rust formatting gate, no writes.
fmt-check:
    cargo fmt --all --check

# Clippy with warnings denied.
lint:
    cargo clippy --all-targets --locked -- -D warnings

# Compile; --locked refuses to rewrite a stale Cargo.lock.
compile:
    cargo build --locked

# Run the test suite.
test:
    cargo test --all --locked

# Lint the install scripts.
shellcheck:
    shellcheck -x install.sh bootstrap .githooks/pre-push-gate.sh tests/install/install_test.sh

# Test install.sh against a local fake release (no network).
install-test:
    sh tests/install/install_test.sh

# Fail when the running rustc is not the version rust-toolchain.toml pins.
toolchain-check:
    #!/usr/bin/env bash
    set -euo pipefail
    pinned="$(sed -n 's/^channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)"
    if ! printf '%s' "$pinned" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+$'; then
        echo "toolchain-check: rust-toolchain.toml must pin an exact version, got '$pinned'" >&2
        exit 1
    fi
    running="$(rustc --version | cut -d' ' -f2)"
    if [ "$running" != "$pinned" ]; then
        echo "toolchain-check: pinned $pinned, rustc reports $running" >&2
        echo "toolchain-check: install rustup or clear RUSTUP_TOOLCHAIN / rustup override" >&2
        exit 1
    fi
    echo "toolchain-check: rustc $running matches the pin."

# Lint commit messages not yet on origin/<base>.
lint-commits base="main":
    #!/usr/bin/env bash
    set -euo pipefail
    ref="origin/{{ base }}"
    if ! git rev-parse --verify --quiet "$ref" >/dev/null; then
        echo "lint-commits: $ref is missing — run 'git fetch origin'." >&2
        exit 1
    fi
    if [ -z "$(git rev-list -n 1 "$ref"..HEAD)" ]; then
        echo "lint-commits: no commits in $ref..HEAD — nothing to lint"
    else
        git std lint --range "$ref"..HEAD
    fi

# The full local gate.
build: toolchain-check check fmt-check compile test lint shellcheck install-test

# Fast gate run by the pre-push hook.
pre-push: lint-commits toolchain-check check fmt-check lint

# Commit-message lint plus the full gate. Run before opening a PR.
verify: lint-commits build

# Make a release commit with git-std (changelog, version bump) on a new branch
# `release/v<version>`. Requires a clean main equal to origin/main whose `ci`
# run passed. Pass git-std options, e.g. `just release --release-as 0.3.0`.
# main accepts pull requests only: merge the branch through one, then run
# `just release-tag`.
release *ARGS: toolchain-check
    #!/usr/bin/env bash
    set -euo pipefail
    [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "release: check out main first" >&2; exit 1; }
    [ -z "$(git status --porcelain)" ] || { echo "release: the working tree is not clean" >&2; exit 1; }
    git fetch origin main --quiet
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "release: main is not equal to origin/main" >&2; exit 1; }
    ci="$(gh run list --workflow ci --commit "$(git rev-parse HEAD)" \
        --json status,conclusion --jq '.[0] | if . == null then "no run" elif .status != "completed" then .status else .conclusion end')"
    [ "$ci" = success ] || { echo "release: ci has not passed on HEAD ($ci)" >&2; exit 1; }
    git switch --quiet --create release/next
    git std bump --no-tag --yes {{ ARGS }} || { git switch --quiet main; git branch --quiet -D release/next; exit 1; }
    cargo metadata --locked --format-version 1 >/dev/null
    branch="release/v$(just _version)"
    git branch --move "$branch"
    echo "release: review the commit, push $branch and open a pull request;"
    echo "release: after the merge, run 'just release-tag' on main"

# Tag the merged release commit and push the tag, which triggers release.yml.
# Requires a clean main equal to origin/main.
release-tag:
    #!/usr/bin/env bash
    set -euo pipefail
    [ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "release-tag: check out main first" >&2; exit 1; }
    [ -z "$(git status --porcelain)" ] || { echo "release-tag: the working tree is not clean" >&2; exit 1; }
    git fetch origin main --tags --quiet
    [ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "release-tag: main is not equal to origin/main" >&2; exit 1; }
    version="$(just _version)"
    newest="$(sed -n 's/^## \[\{0,1\}\([0-9][^] ]*\).*/\1/p' CHANGELOG.md | head -n 1)"
    [ "$version" = "$newest" ] || { echo "release-tag: Cargo.toml has $version but the newest heading of CHANGELOG.md is $newest" >&2; exit 1; }
    case "$(git log -1 --format=%s)" in
        "chore(release): $version"|"chore(release): $version (#"*) ;;
        *) echo "release-tag: HEAD is not the release commit of $version" >&2; exit 1 ;;
    esac
    ! git rev-parse --quiet --verify "refs/tags/v$version" >/dev/null || { echo "release-tag: v$version exists" >&2; exit 1; }
    git tag --annotate "v$version" --message "$version"
    git push origin "refs/tags/v$version"

# Print the version in Cargo.toml.
_version:
    @sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1

# Set up a fresh clone.
install:
    ./bootstrap

# Remove build artifacts.
clean:
    rm -rf target
