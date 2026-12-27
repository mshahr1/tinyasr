FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml LICENSE README.md ./
COPY src src
COPY api/Cargo.toml api/
COPY api/src api/src
RUN cargo build -j 2 --release --manifest-path api/Cargo.toml
COPY models/fa.tzf.gz models/silero_vad.onnx.gz /models/
RUN gzip -d /models/*.gz

FROM debian:bookworm-slim AS audio
WORKDIR /build
RUN sed -i 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/debian.sources && \
    apt-get update && apt-get install -y --no-install-recommends build-essential nasm xz-utils zlib1g-dev && \
    apt-get source ffmpeg
RUN cd ffmpeg-*/ && ./configure --disable-everything --disable-autodetect --enable-zlib \
    --disable-doc --disable-debug --disable-network --disable-ffplay --disable-ffprobe \
    --enable-ffmpeg --enable-protocol=pipe --enable-indev=lavfi \
    --enable-filter=anullsrc,anull,aformat,aresample,atrim,asetpts \
    --enable-demuxer=matroska,ogg,wav,mp3,flac,aac,mov,amr \
    --enable-parser=opus,vorbis,flac,mpegaudio,aac,aac_latm \
    --enable-decoder=opus,vorbis,flac,mp3,mp3float,aac,aac_latm,alac,amrnb,amrwb,pcm_u8,pcm_s16le,pcm_s24le,pcm_s32le,pcm_f32le,pcm_f64le,pcm_mulaw,pcm_alaw \
    --enable-encoder=pcm_f32le,pcm_s16le --enable-muxer=pcm_f32le,wav && \
    make -j2 ffmpeg && install -s ffmpeg /usr/local/bin/ffmpeg && \
    ffmpeg -v error -f lavfi -i anullsrc=r=16000:cl=mono -t 1 -f wav pipe:1 > /tmp/test.wav && \
    ffmpeg -nostdin -v error -protocol_whitelist pipe -format_whitelist wav -i pipe:0 -ac 1 -ar 16000 -f f32le pipe:1 < /tmp/test.wav > /tmp/test.pcm && \
    test "$(wc -c < /tmp/test.pcm)" -eq 64000

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl zlib1g && rm -rf /var/lib/apt/lists/*
COPY --from=audio /usr/local/bin/ffmpeg /usr/local/bin/ffmpeg
COPY --from=build /src/api/target/release/tinyasr-api /usr/local/bin/
COPY --from=build /models /models
COPY LICENSE /usr/share/doc/tinyasr/LICENSE
USER 65532:65532
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=4s --start-period=15s CMD curl -fsS http://127.0.0.1:8000/health || exit 1
ENTRYPOINT ["tinyasr-api"]
