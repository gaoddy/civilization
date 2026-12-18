# room-service 运行镜像。构建上下文为仓库根：protocol crate 引用根 protocol/generated。
FROM rust:1.99.1-bookworm AS builder
WORKDIR /src
COPY server/ /src/server/
COPY protocol/ /src/protocol/
WORKDIR /src/server
RUN cargo build --locked --release -p room-service

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home /nonexistent --shell /usr/sbin/nologin room-service
COPY --from=builder /src/server/target/release/room-service /usr/local/bin/room-service
# 机器人权重随镜像发布：目录来自本地训练产物（output/ 为纯缓存，可追溯信息是
# manifest.json 的 weights_version 与 catalog_hash）。镜像内文件对所有用户可读，
# 容器以 10001 运行；未启用 BOT_POLICY=neural 的部署不会读取该目录。
# 权重可选：源目录缺失时 make deploy-image 建空目录让 COPY 成立，这里再删掉空目录，
# 镜像不保留空模型目录；运行时加载失败按回退规则退回启发式。
ARG BOT_MODEL_DIR=output/models/full-game
COPY --chmod=755 ${BOT_MODEL_DIR}/ /models/full-game/
RUN rmdir /models/full-game 2>/dev/null || true
USER 10001
EXPOSE 8080
ENTRYPOINT ["room-service"]
