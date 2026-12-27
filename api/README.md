# TinyASR Persian API (GPL-3.0-or-later)
Overlay for https://github.com/mshahr1/tinyasr (inspected at 39021c5372df3d311c9968583c60331e03ab097b). Extract at repository root. Native Rust library, 2 threads, beam 4. Uses the fork's compressed Persian and Silero files at build time; no runtime downloads.

Local build from repository root (Linux amd64):
```sh
docker build -f api/Dockerfile -t local/tinyasr:dev .
cd api
umask 077
printf 'API_KEY=%s\n' "$(openssl rand -hex 32)" > .env
echo ASR_IMAGE=local/tinyasr:dev >> .env
docker compose up -d
```
For GHCR instead, enable Actions on the fork, push to main or manually run Persian ASR image on main. Use api/compose.yaml without ASR_IMAGE for latest or set ASR_IMAGE=ghcr.io/mshahr1/tinyasr:COMMIT_SHA. Private package: docker login ghcr.io with read:packages. Keep corresponding source and licenses available to image recipients.

```sh
. ./.env
curl -f http://127.0.0.1:18080/health
curl -f -H "Authorization: Bearer $API_KEY" http://127.0.0.1:18080/v1/models
curl -f -H "Authorization: Bearer $API_KEY" -F file=@voice.webm -F model=tinyasr-fa -F language=fa http://127.0.0.1:18080/v1/audio/transcriptions
```
Only Persian. whisper-1 is an alias. response_format=json (default) or text. No streaming. Limit 50 MiB multipart body, 30 min audio, decoder wall timeout 180s including backpressure. One upload/job; retry 429 with backoff. Use WAV/WebM/OGG/MP3; non-streamable M4A may require conversion. Audio is temporarily spooled to tmpfs. No transcript logging. Use TLS at proxy, preserve Authorization and paths, limit request rates, configure client/server timeouts. Health endpoint unauthenticated. Host HAProxy backend (route a dedicated hostname to it):
```
backend tinyasr
    mode http
    timeout server 210s
    option httpchk GET /health
    server asr 127.0.0.1:18080 check
```
For bridge-mode HAProxy, host loopback is not reachable: use a shared private network and tinyasr:8000 instead. Never commit .env.
