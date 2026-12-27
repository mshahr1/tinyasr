use axum::{Json, Router, extract::{DefaultBodyLimit, Multipart, Request, State}, http::StatusCode, middleware::{self, Next}, response::{IntoResponse, Response}, routing::{get, post}};
use serde_json::{Value, json};
use std::{env, io::{Read, Seek}, process::{Command, Stdio}, sync::{Arc, Mutex}, time::Instant};
use tinyasr::{Models, Transcription};

const ID: &str = "tinyasr-fa";
type Shared = Arc<Mutex<Models>>;
type Error = (StatusCode, Json<Value>);
fn err(status: StatusCode, message: &str) -> Error {
    (status, Json(json!({"error":{"message":message,"type":"api_error"}})))
}
fn bad() -> Error { err(StatusCode::BAD_REQUEST,"Invalid audio or form; use tinyasr-fa, fa and json or text") }
fn internal() -> Error { err(StatusCode::INTERNAL_SERVER_ERROR,"Processing error") }

#[derive(Clone, Copy)]
struct Config {
    threads: usize, beam: usize, upload: usize, seconds: usize,
    ff_threads: usize, timeout: usize, info: bool,
}
fn number(name: &str, default: usize, max: usize) -> usize {
    match env::var(name) {
        Err(env::VarError::NotPresent) => default,
        value => value.ok().and_then(|v| v.parse::<usize>().ok())
            .filter(|v| (1..=max).contains(v))
            .unwrap_or_else(|| panic!("{name} must be 1..={max}")),
    }
}
impl Config {
    fn load() -> Self {
        Self {
            threads: number("ASR_THREADS",2,16), beam: number("ASR_BEAM_SIZE",4,16),
            upload: number("MAX_UPLOAD_MB",50,512), seconds: number("MAX_AUDIO_SECONDS",1800,14400),
            ff_threads: number("FFMPEG_THREADS",1,8), timeout: number("FFMPEG_TIMEOUT",180,7200),
            info: match env::var("LOG_LEVEL").unwrap_or_else(|_| "info".into()).as_str() {
                "info" => true, "error" => false, _ => panic!("LOG_LEVEL must be info or error"),
            },
        }
    }
}
fn recognize(cfg: Config, mut file: std::fs::File, model: Shared, permit: tokio::sync::OwnedSemaphorePermit) -> Result<String,Error> {
    let _permit = permit;
    let start = Instant::now();
    file.rewind().map_err(|_| internal())?;
    let mut child = Command::new("timeout").args(["-k","2",&cfg.timeout.to_string(),"ffmpeg","-nostdin","-v","error","-threads",&cfg.ff_threads.to_string(),
        "-protocol_whitelist","pipe","-format_whitelist","matroska,webm,ogg,wav,mp3,flac,aac,mov,mp4,m4a,3gp,3g2,mj2,amr",
        "-i","pipe:0","-map","0:a:0","-t",&(cfg.seconds+1).to_string(),"-ac","1","-ar","16000","-f","f32le","pipe:1"])
        .stdin(file).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|internal())?;
    let result = (|| {
        let m = model.lock().map_err(|_|internal())?;
        let mut tr = Transcription::new(&m,"fa",cfg.beam).map_err(|_|internal())?;
        let mut out = child.stdout.take().unwrap();
        let mut buf = [0u8;64000];
        let mut total = 0;
        let mut words = vec![];
        loop {
            let mut n = 0;
            while n < buf.len() {
                let count = out.read(&mut buf[n..]).map_err(|_|bad())?;
                if count == 0 { break; }
                n += count;
            }
            if n == 0 { break; }
            total += n;
            if total > cfg.seconds * 64000 { return Err(err(StatusCode::PAYLOAD_TOO_LARGE,"Audio duration limit exceeded")); }
            let pcm: Vec<f32> = buf[..n].chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            tr.push(&pcm);
            words.extend(tr.by_ref().flatten().map(|w|w.text));
        }
        if total == 0 { return Err(bad()); }
        tr.finish();
        words.extend(tr.flatten().map(|w|w.text));
        if cfg.info { eprintln!("audio_seconds={} elapsed_ms={}",total as f64/64000.,start.elapsed().as_millis()); }
        Ok(words.join(" "))
    })();
    let status = child.wait().map_err(|_|internal())?;
    let text = result?;
    if !status.success() {
        eprintln!("Audio conversion failed: {status}");
        return Err(bad());
    }
    Ok(text)
}

#[derive(Clone)]
struct App { cfg: Config, model: Shared, slot: Arc<tokio::sync::Semaphore> }
async fn transcribe(State(app): State<App>, mut form: Multipart) -> Result<Response,Error> {
    use tokio::io::AsyncWriteExt;
    let permit = app.slot.try_acquire_owned().map_err(|_|err(StatusCode::TOO_MANY_REQUESTS,"Busy; retry later"))?;
    let mut upload = None;
    let mut plain = false;
    while let Some(mut part) = form.next_field().await.map_err(|_|bad())? {
        let name = part.name().unwrap_or("").to_owned();
        if name == "file" {
            if upload.is_some() { return Err(bad()); }
            let mut file = tokio::fs::File::from_std(tempfile::tempfile().map_err(|_|internal())?);
            while let Some(bytes) = part.chunk().await.map_err(|_|bad())? {
                file.write_all(&bytes).await.map_err(|_|internal())?;
            }
            file.flush().await.map_err(|_|internal())?;
            upload = Some(file.into_std().await);
        } else {
            let value = part.text().await.map_err(|_|bad())?;
            match (name.as_str(), value.as_str()) {
                ("response_format","text") => plain=true,
                ("response_format","json") | ("language","fa") | ("model",ID | "whisper-1") => (),
                ("model" | "language" | "response_format",_) => return Err(bad()),
                _ => (),
            }
        }
    }
    let file = upload.ok_or_else(bad)?;
    let text = tokio::task::spawn_blocking(move || recognize(app.cfg,file,app.model,permit)).await.map_err(|_|internal())??;
    Ok(if plain { text.into_response() } else { Json(json!({"text":text})).into_response() })
}

#[tokio::main(worker_threads=2)]
async fn main() {
    let key = env::var("API_KEY").expect("API_KEY required");
    assert!(key.len() >= 24,"Use a long random key");
    let mut model = Models::load_file("/models/fa.tzf","/models/silero_vad.onnx").unwrap();
    let cfg = Config::load();
    model.set_threads(cfg.threads);
    Transcription::new(&model,"fa",cfg.beam).unwrap();
    let app = Router::new()
        .route("/v1/models",get(|| async {Json(json!({"object":"list","data":[{"id":ID,"object":"model","created":0,"owned_by":"local"}]}))}))
        .route("/v1/audio/transcriptions",post(transcribe))
        .layer(DefaultBodyLimit::max(cfg.upload*1024*1024))
        .route_layer(middleware::from_fn(move |req: Request,next: Next| {
            let token = format!("Bearer {key}");
            async move {
                if req.headers().get("authorization").map(|v|v.as_bytes()) != Some(token.as_bytes()) {
                    return err(StatusCode::UNAUTHORIZED,"Unauthorized").into_response();
                }
                next.run(req).await
            }
        }))
        .route("/health",get(||async {"ok"}))
        .with_state(App{cfg,model:Arc::new(Mutex::new(model)),slot:Arc::new(tokio::sync::Semaphore::new(1))});
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8000").await.unwrap();
    axum::serve(listener,app).await.unwrap();
}
