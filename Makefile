# Ports and connection strings used by the test/sqlx targets. Override on the
# command line or in your environment, e.g. `make test KOBLOAD_TEST_DB_PORT=15434`.
KOBLOAD_TEST_DB_PORT ?= 5434
TEST_DATABASE_URL ?= postgres://kobload:kobload@localhost:$(KOBLOAD_TEST_DB_PORT)/kobload_test
# Exported so docker-compose.test.yml sees the same port.
export KOBLOAD_TEST_DB_PORT

.PHONY: all quick web install up fmt fmt-api fmt-usenet fmt-torrent fmt-web lint lint-api lint-usenet lint-torrent lint-web check check-web check-web-v2 sqlx-check sqlx-prepare sqlx-migrate build build-api build-usenet build-torrent build-web build-web-v2 test test-api test-usenet test-torrent test-web-v2 test-db-up test-db-down docker-push tools

# sqlx-cli is needed only by the sqlx-* targets. Fail with instructions rather
# than cargo's opaque "no such subcommand".
define require_sqlx_cli
	@cargo sqlx --version >/dev/null 2>&1 || { \
		echo "sqlx-cli not installed. Run:"; \
		echo "  cargo install sqlx-cli --no-default-features --features postgres,rustls"; \
		exit 1; }
endef

all: fmt lint check build test

# Quick build check - skips slow backend tests
quick: fmt lint check build

# Web-only checks - for frontend-only changes
web: fmt-web lint-web check-web check-web-v2 build-web build-web-v2 test-web-v2

fmt: fmt-api fmt-usenet fmt-torrent fmt-web
lint: lint-api lint-usenet lint-torrent lint-web
check: check-web check-web-v2 sqlx-check
build: build-api build-usenet build-torrent build-web build-web-v2

fmt-api:
	cargo fmt --manifest-path api/Cargo.toml

lint-api:
	SQLX_OFFLINE=true cargo clippy --manifest-path api/Cargo.toml --all-targets -- -D warnings

# The usenet engine and its wire crate need no database. Packages are named rather than
# `--all`, which would also reformat the koblibs path dependencies.
USENET_PACKAGES := -p kobload-usenet -p usenet-proto -p engine-kit

fmt-usenet:
	cargo fmt $(USENET_PACKAGES)

lint-usenet:
	cargo clippy $(USENET_PACKAGES) --all-targets -- -D warnings

build-usenet:
	cargo build -p kobload-usenet

test-usenet:
	cargo test $(USENET_PACKAGES)

TORRENT_PACKAGES := -p kobload-torrent -p torrent-proto

fmt-torrent:
	cargo fmt $(TORRENT_PACKAGES)

lint-torrent:
	cargo clippy $(TORRENT_PACKAGES) --all-targets -- -D warnings

build-torrent:
	cargo build -p kobload-torrent

test-torrent:
	cargo test $(TORRENT_PACKAGES)

# Verify .sqlx cache matches code. If stale, run: make sqlx-prepare
# `-- --all-targets` so test-only query macros (api/tests/) are included; without
# it, `lint-api` (clippy --all-targets) surfaces them as SQLX_OFFLINE cache misses.
# `--all` so koblibs' nats-jobs (a dep, not a workspace member) is force-recompiled and
# re-emits its job_status queries. Without it those nine entries appear or vanish
# depending only on whether cargo happened to rebuild the dep.
sqlx-check: test-db-up sqlx-migrate
	$(require_sqlx_cli)
	DATABASE_URL=$(TEST_DATABASE_URL) cargo sqlx prepare --workspace --all --check -- --all-targets

# Regenerate .sqlx cache from current code + DB schema
sqlx-prepare: test-db-up sqlx-migrate
	$(require_sqlx_cli)
	DATABASE_URL=$(TEST_DATABASE_URL) cargo sqlx prepare --workspace --all -- --all-targets

# Apply migrations to the test database
sqlx-migrate: test-db-up
	$(require_sqlx_cli)
	DATABASE_URL=$(TEST_DATABASE_URL) cargo sqlx migrate run --source api/migrations

# No RUSTFLAGS on cargo steps: they replace .cargo/config rustflags (mold, cfgs) and fork the
# whole dependency build. Clippy's -D warnings already denies rustc warnings.
build-api:
	SQLX_OFFLINE=true cargo build --manifest-path api/Cargo.toml

# Install web dependencies. Needs the koblibs sibling checkout — both apps pull
# @koblibs/ui from file:../../koblibs.
install:
	npm --prefix web ci
	npm --prefix web-v2 ci

# The web targets no-op with a notice on a fresh clone so `make` still works
# before `make install`. Real npm failures still fail the build.
fmt-web:
	@if [ -d web/node_modules ]; then npm --prefix web run format; else echo "web: skipping format (run 'make install')"; fi
	@if [ -d web-v2/node_modules ]; then npm --prefix web-v2 run format; else echo "web-v2: skipping format (run 'make install')"; fi

lint-web:
	@if [ -d web/node_modules ]; then npm --prefix web run lint; else echo "web: skipping lint (run 'make install')"; fi
	@if [ -d web-v2/node_modules ]; then npm --prefix web-v2 run lint; else echo "web-v2: skipping lint (run 'make install')"; fi

check-web:
	@if [ -d web/node_modules ]; then npm --prefix web run check; else echo "web: skipping check (run 'make install')"; fi

build-web:
	@if [ -d web/node_modules ]; then npm --prefix web run build; else echo "web: skipping build (run 'make install')"; fi

check-web-v2:
	@if [ -d web-v2/node_modules ]; then npm --prefix web-v2 run format:check && npm --prefix web-v2 run check; else echo "web-v2: skipping check (run 'make install')"; fi

build-web-v2:
	@if [ -d web-v2/node_modules ]; then npm --prefix web-v2 run build; else echo "web-v2: skipping build (run 'make install')"; fi

test-web-v2:
	@if [ -d web-v2/node_modules ]; then npm --prefix web-v2 test; else echo "web-v2: skipping tests (run 'make install')"; fi

test: test-api test-usenet test-torrent test-web-v2

test-db-up:
	docker compose -f docker-compose.test.yml up -d --wait

test-db-down:
	docker compose -f docker-compose.test.yml down

test-api: test-db-up
	@DATABASE_URL=$(TEST_DATABASE_URL) \
	cargo test --manifest-path api/Cargo.toml -- --test-threads=4; \
	EXIT_CODE=$$?; \
	$(MAKE) test-db-down; \
	exit $$EXIT_CODE

# Publish release images. Maintainers only — needs push rights on the registry.
# Same variable docker-compose.yml uses, so a fork can set KOBLOAD_REGISTRY once
# in .env and it applies to both.
KOBLOAD_REGISTRY ?= ghcr.io/kobbler-media
ifdef REGISTRY
export KOBLOAD_REGISTRY := $(REGISTRY)
endif
REGISTRY ?= $(KOBLOAD_REGISTRY)
KOBLOAD_TAG ?= latest
ifdef TAG
export KOBLOAD_TAG := $(TAG)
endif

docker-push: tools
	docker compose build api web usenet torrent
	docker compose push api web usenet torrent
	@echo ""
	@echo "=== Pushed digests ==="
	@docker inspect $(REGISTRY)/kobload:$(KOBLOAD_TAG) --format '  api: {{index .RepoDigests 0}}' 2>/dev/null || true
	@docker inspect $(REGISTRY)/kobload-web:$(KOBLOAD_TAG) --format '  web: {{index .RepoDigests 0}}' 2>/dev/null || true
	@docker inspect $(REGISTRY)/kobload-usenet:$(KOBLOAD_TAG) --format '  usenet: {{index .RepoDigests 0}}' 2>/dev/null || true
	@docker inspect $(REGISTRY)/kobload-torrent:$(KOBLOAD_TAG) --format '  torrent: {{index .RepoDigests 0}}' 2>/dev/null || true
	@echo ""
	@echo "Pruning old build artifacts..."
	docker image prune -f --filter "dangling=true"

# Base image with FFmpeg, chromaprint and the archive tools the API links
# against. Required before any `docker compose ... --build` of the api service
# — skip it and the build fails with a "pull access denied" error that reads
# like a registry auth problem rather than a missing local image.
tools:
	docker build -f docker/tools.Dockerfile -t kobload-tools:latest .

# Builds the base image first if missing, then starts the stack.
up:
	@docker image inspect kobload-tools:latest >/dev/null 2>&1 || $(MAKE) tools
	docker compose up -d --build