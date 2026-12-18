# ビルドステージ
# Debian bookwormベースのRustイメージを使用（実行環境と同じGLIBCバージョン）
FROM rust:1.96.0-bookworm AS builder

# Dockerのビルド時にコミットIDを受け取る
ARG GIT_SHA=unknown

# Rustのコンパイル環境へ渡す
ENV GIT_SHA=${GIT_SHA}

# GLIBCバージョンを確認（デバッグ用）
RUN ldd --version | head -n1

# 作業ディレクトリを設定
WORKDIR /usr/src/hyperdashi

# ソースコードをコピー
COPY . .

# アプリケーションをビルド（オフラインモード）
ENV SQLX_OFFLINE=true

# リンカーをmoldに設定してビルド時間とメモリ使用量を削減
RUN apt-get update && apt-get install -y mold && rm -rf /var/lib/apt/lists/*
ENV RUSTFLAGS="-C link-arg=-fuse-ld=mold"
RUN cargo build --locked --release --bin hyperdashi-server && \
    test -x target/release/hyperdashi-server && \
    test "$(stat -c %s target/release/hyperdashi-server)" -gt 1000000

# 実行ステージ
FROM debian:bookworm-slim

# Dockerのビルド時にコミットIDを受け取る
ARG GIT_SHA=unknown
# DockerイメージのメタデータにコミットIDを保存する
LABEL org.opencontainers.image.revision=${GIT_SHA}

# GLIBCバージョンを確認（デバッグ用）
RUN ldd --version | head -n1

# 必要なランタイムライブラリをインストール
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    libpq5 \
    curl \
    && rm -rf /var/lib/apt/lists/*

# 非rootユーザーを作成
RUN useradd -m -u 1000 -U hyperdashi

# アプリケーションをコピー
COPY --from=builder /usr/src/hyperdashi/target/release/hyperdashi-server /usr/local/bin/hyperdashi-server

# マイグレーションファイルをコピー
COPY --from=builder /usr/src/hyperdashi/migrations /app/migrations


# 作業ディレクトリを設定
WORKDIR /app

# データディレクトリとアップロードディレクトリを作成し、所有権を変更
RUN mkdir -p /app/data /app/uploads && chown -R hyperdashi:hyperdashi /app

# hyperdashiユーザーに切り替え
USER hyperdashi

# ポートを公開
EXPOSE 8080

# ヘルスチェック
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/api/v1/health || exit 1

# アプリケーションを直接実行
CMD ["hyperdashi-server"]
