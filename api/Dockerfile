FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml LICENSE README.md ./
COPY src src
COPY api/Cargo.toml api/
COPY api/src api/src
RUN cargo build -j 2 --release --manifest-path api/Cargo.toml
COPY models/fa.tzf.gz models/silero_vad.onnx.gz /models/
RUN gzip -d /models/*.gz

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg curl && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/api/target/release/tinyasr-api /usr/local/bin/
COPY --from=build /models /models
COPY LICENSE /usr/share/doc/tinyasr/LICENSE
USER 65532:65532
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=4s --start-period=15s CMD curl -fsS http://127.0.0.1:8000/health || exit 1
ENTRYPOINT ["tinyasr-api"]
