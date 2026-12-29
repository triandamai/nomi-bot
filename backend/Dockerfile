# syntax=docker/dockerfile:1
# Build from the repo root: docker build -f backend/Dockerfile .

FROM rust:1.98-bookworm AS builder
WORKDIR /app
COPY proto/gen/rust proto/gen/rust
COPY runtime/crates/nomibot-core runtime/crates/nomibot-core
COPY backend backend
WORKDIR /app/backend
# Cargo compares dates, and copied files can be older than the cached build. Touching them makes
# sure our own code is always built again; the libraries stay cached.
RUN find /app -name '*.rs' -not -path '*/target/*' -exec touch {} +
RUN --mount=type=cache,target=/usr/local/cargo/registry \
	--mount=type=cache,target=/app/backend/target \
	cargo build --release --locked --bin foundation-server \
	&& cp target/release/foundation-server /usr/local/bin/

FROM debian:bookworm-slim
RUN apt-get update \
	&& apt-get install -y --no-install-recommends ca-certificates \
	&& rm -rf /var/lib/apt/lists/* \
	&& useradd --system --no-create-home app
COPY --from=builder /usr/local/bin/foundation-server /usr/local/bin/
USER app
# Settings come from the environment. backend/.env.example lists them.
EXPOSE 8080
CMD ["foundation-server"]
