CODESIGN_IDENTITY ?= Developer ID Application: Tian Chen (P5YL2MWHJ8)
INSTALL_BIN ?= $(HOME)/.cargo/bin/rect-rs
TARGET_DIR := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -c "import sys,json; print(json.load(sys.stdin)['target_directory'])" 2>/dev/null || echo target)
VERSION := $(shell cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -c "import sys,json; print([p['version'] for p in json.load(sys.stdin)['packages'] if p['name']=='rect-rs'][0])" 2>/dev/null || echo 0.1.0)

build:
	@cargo build --workspace

check:
	@cargo check --workspace --all-targets --all-features

fmt:
	@cargo +nightly fmt --all

lint:
	@cargo +nightly fmt --all -- --check
	@cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
	@cargo nextest run --workspace --all-features
	@cargo test --workspace --all-features --doc

audit:
	@cargo audit
	@cargo deny check

ci: lint test audit

install:
	@cargo build --release -p rect-rs
	@mkdir -p "$(dir $(INSTALL_BIN))"
	@cp "$(TARGET_DIR)/release/rect-rs" "$(INSTALL_BIN)"
	@if security find-identity -v -p codesigning 2>/dev/null | grep -Fq "$(CODESIGN_IDENTITY)"; then \
		codesign --force --options runtime --timestamp --sign "$(CODESIGN_IDENTITY)" "$(INSTALL_BIN)"; \
		codesign --verify --strict --verbose=2 "$(INSTALL_BIN)"; \
	else \
		codesign --force --sign - "$(INSTALL_BIN)"; \
	fi
	@echo "Installed signed rect-rs to $(INSTALL_BIN)"

release-macos:
	@rm -rf dist && mkdir -p dist/stage
	@cargo build --release --target aarch64-apple-darwin -p rect-rs
	@cargo build --release --target x86_64-apple-darwin -p rect-rs
	@lipo -create \
		"$(TARGET_DIR)/aarch64-apple-darwin/release/rect-rs" \
		"$(TARGET_DIR)/x86_64-apple-darwin/release/rect-rs" \
		-output dist/stage/rect-rs-universal
	@for arch in aarch64-apple-darwin x86_64-apple-darwin universal-apple-darwin; do \
		mkdir -p "dist/stage/$$arch"; \
		if [ "$$arch" = "universal-apple-darwin" ]; then \
			cp dist/stage/rect-rs-universal "dist/stage/$$arch/rect-rs"; \
		else \
			cp "$(TARGET_DIR)/$$arch/release/rect-rs" "dist/stage/$$arch/rect-rs"; \
		fi; \
		codesign --force --options runtime --timestamp --sign "$(CODESIGN_IDENTITY)" "dist/stage/$$arch/rect-rs"; \
		codesign --verify --strict --verbose=2 "dist/stage/$$arch/rect-rs"; \
		cp README.md LICENSE.md "dist/stage/$$arch/"; \
		tar -C "dist/stage/$$arch" -czf "dist/rect-rs-v$(VERSION)-$$arch.tar.gz" rect-rs README.md LICENSE.md; \
	done
	@(cd dist && shasum -a 256 rect-rs-v$(VERSION)-*.tar.gz > SHA256SUMS.txt)
	@rm -rf dist/stage
	@ls -lh dist/

doc-backend:
	@if command -v clade >/dev/null 2>&1 && clade auth status --json 2>/dev/null | grep -q '"origin"'; then \
		echo clade; \
	elif command -v clade >/dev/null 2>&1; then \
		echo "clade is installed but not logged in: run 'clade login' (or 'clade doctor')" >&2; \
		exit 1; \
	else \
		echo local; \
	fi

check-agent-sync:
	@cmp -s CLAUDE.md AGENTS.md || { \
		echo "AGENTS.md must stay in sync with CLAUDE.md"; \
		echo "Update both files with the same shared project instructions."; \
		exit 1; \
	}
	@tmp_dir=$$(mktemp -d); \
	trap 'rm -rf "$$tmp_dir"' EXIT; \
	cp -R .claude/skills "$$tmp_dir/expected-skills"; \
	find "$$tmp_dir/expected-skills" -name SKILL.md -exec perl -0pi -e 's/CLAUDE\.md/AGENTS.md/g; s/Claude/Codex/g; s/claude/codex/g' {} +; \
	diff -ru --exclude agents "$$tmp_dir/expected-skills" .agents/skills || { \
		echo "Codex skills must stay in sync with Claude skills after Claude-to-Codex renaming."; \
		echo "Update .claude/skills first, then mirror the shared content into .agents/skills."; \
		exit 1; \
	}

release:
	@cargo release tag --execute
	@git cliff -o CHANGELOG.md
	@git commit -a -n -m "Update CHANGELOG.md" || true
	@git push origin master
	@cargo release push --execute

update-submodule:
	@git submodule update --init --recursive --remote

.PHONY: build check fmt lint test audit ci install release-macos doc-backend check-agent-sync release update-submodule
