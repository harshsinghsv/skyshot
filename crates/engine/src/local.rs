//! Turns speech into words on this computer, while the user is still talking. Nothing is sent
//! anywhere. It uses sherpa-onnx (Apache-2.0), fetched together with its speech model only when
//! the user asks for it, so SkyShot itself stays small.

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use libloading::Library;
use ring::digest;

/// What `Config::stt_provider` says for this computer.
pub const ID: &str = "local";

const RATE: i32 = 16_000;

#[cfg(windows)]
const LIB: &str = "sherpa-onnx-c-api.dll";
#[cfg(target_os = "macos")]
const LIB: &str = "libsherpa-onnx-c-api.dylib";
#[cfg(target_os = "linux")]
const LIB: &str = "libsherpa-onnx-c-api.so";

type Str = *const c_char;

/// `SherpaOnnxOnlineRecognizerConfig` of version 2.0.4, whose exact build is what gets fetched.
#[repr(C)]
struct Settings {
    sample_rate: i32,
    feature_dim: i32,
    encoder: Str,
    decoder: Str,
    joiner: Str,
    /// Paraformer (2) and Zipformer CTC (1), not used.
    other_models: [Str; 3],
    tokens: Str,
    num_threads: i32,
    provider: Str,
    debug: i32,
    model_type: Str,
    modeling_unit: Str,
    bpe_vocab: Str,
    tokens_buf: Str,
    tokens_buf_size: i32,
    /// NeMo CTC, T-one and Kaldi, not used.
    more_models: [Str; 3],
    decoding_method: Str,
    max_active_paths: i32,
    enable_endpoint: i32,
    rules: [f32; 3],
    hotwords_file: Str,
    hotwords_score: f32,
    graph: Str,
    max_active: i32,
    rule_fsts: Str,
    rule_fars: Str,
    blank_penalty: f32,
    hotwords_buf: Str,
    hotwords_buf_size: i32,
    replacer: [Str; 3],
}

#[repr(C)]
struct Found {
    text: Str,
    // What follows isn't read.
}

macro_rules! api {
    ($($name:ident: $symbol:literal = fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Last, so that it's unloaded after everything that points into it.
            _lib: Library,
        }
        impl Api {
            fn load(file: &Path) -> Result<Self> {
                // SAFETY: the file's checksum was compared when it was fetched, and the signatures
                // are those in its header.
                unsafe {
                    let lib = open(file)?;
                    Ok(Self { $($name: *lib.get($symbol)?,)* _lib: lib })
                }
            }
        }
    };
}

api! {
    create: b"SherpaOnnxCreateOnlineRecognizer\0" = fn(*const Settings) -> *const c_void;
    destroy: b"SherpaOnnxDestroyOnlineRecognizer\0" = fn(*const c_void);
    stream: b"SherpaOnnxCreateOnlineStream\0" = fn(*const c_void) -> *const c_void;
    end: b"SherpaOnnxDestroyOnlineStream\0" = fn(*const c_void);
    accept: b"SherpaOnnxOnlineStreamAcceptWaveform\0" = fn(*const c_void, i32, *const f32, i32);
    ready: b"SherpaOnnxIsOnlineStreamReady\0" = fn(*const c_void, *const c_void) -> i32;
    decode: b"SherpaOnnxDecodeOnlineStream\0" = fn(*const c_void, *const c_void);
    result: b"SherpaOnnxGetOnlineStreamResult\0" = fn(*const c_void, *const c_void) -> *const Found;
    drop_result: b"SherpaOnnxDestroyOnlineRecognizerResult\0" = fn(*const Found);
}

#[cfg(windows)]
unsafe fn open(file: &Path) -> Result<Library> {
    use libloading::os::windows::{Library as Win, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32};
    // It brings its own onnxruntime.dll, and Windows has an older one of that name. This way
    // needs the full path.
    Ok(Win::load_with_flags(std::path::absolute(file)?, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)?.into())
}

#[cfg(unix)]
unsafe fn open(file: &Path) -> Result<Library> {
    use libloading::os::unix::{Library as Unix, RTLD_GLOBAL, RTLD_NOW};
    // It needs the file beside it, and finds that one once it's loaded.
    if let Some(runtime) = file.parent().and_then(|d| find(d, &|n| n.starts_with("libonnxruntime.") && !n.contains("providers"))) {
        std::mem::forget(Unix::open(Some(runtime), RTLD_NOW | RTLD_GLOBAL));
    }
    Ok(Library::new(file)?)
}

fn find(dir: &Path, wanted: &impl Fn(&str) -> bool) -> Option<PathBuf> {
    let all: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    let here = all.iter().find(|p| p.is_file() && p.file_name().and_then(|n| n.to_str()).is_some_and(wanted));
    here.cloned().or_else(|| all.iter().filter(|p| p.is_dir()).find_map(|d| find(d, wanted)))
}

/// One of the two files to fetch. The checksums are those of the release, so nothing else gets in.
struct Part {
    name: &'static str,
    from: &'static str,
    size: u64,
    sha256: &'static str,
}

const MODEL: Part = Part {
    name: "sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-160ms-int8-2026-06-11",
    from: "asr-models",
    size: 475_273_363,
    sha256: "a81909a1780d84cff16d73c15e13e67d9d81d8839faf14870d507d8499f7a61a",
};

#[cfg(all(windows, target_arch = "x86_64"))]
const ENGINE: Part = Part {
    name: "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts-lib",
    from: "v2.0.4",
    size: 8_477_986,
    sha256: "cb82aa455d4058ab68b64ba0db79f35aabc407c93b679608116555ea1b6a18ae",
};
#[cfg(all(windows, target_arch = "aarch64"))]
const ENGINE: Part = Part {
    name: "sherpa-onnx-v2.0.4-win-arm64-shared-MT-Release-no-tts-lib",
    from: "v2.0.4",
    size: 8_009_854,
    sha256: "e8a8f3968e0dc932a952adb926025eaad4c750f1c92505ff34f0c87af3a92133",
};
#[cfg(target_os = "macos")]
const ENGINE: Part = Part {
    name: "sherpa-onnx-v2.0.4-osx-universal2-shared-no-tts-lib",
    from: "v2.0.4",
    size: 20_060_312,
    sha256: "0f39ddf8f652b8753547c54e649190fdb406feb700e6c65df3ce0b19b30ebaa0",
};
#[cfg(target_os = "linux")]
const ENGINE: Part = Part {
    name: "sherpa-onnx-v2.0.4-linux-x64-shared-no-tts-lib",
    from: "v2.0.4",
    size: 10_496_079,
    sha256: "dcf27991f0c4becbc631087df6bb7459ebd9a87cbf7d92d5fbd4c77a7ba61293",
};

/// How much there is to fetch, to show before anything is.
pub const MEGABYTES: u64 = (MODEL.size + ENGINE.size) / 1_000_000;

fn dir() -> PathBuf {
    match std::env::var_os("SKYSHOT_CONFIG_DIR") {
        Some(d) => PathBuf::from(d).join("speech"),
        None => crate::sys::data_dir().join("speech"),
    }
}

pub fn installed() -> bool {
    dir().join(ENGINE.name).is_dir() && dir().join(MODEL.name).is_dir()
}

/// Opens what was fetched.
pub fn load() -> Result<Arc<Model>> {
    Model::load(&dir().join(ENGINE.name), &dir().join(MODEL.name))
}

static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Gives up on a download. What has come in stays, so the next try goes on from there.
pub fn cancel() {
    STOP.store(true, SeqCst);
}

/// Fetches the engine and its model, checks both and unpacks them. `progress` gets percents.
pub async fn install(progress: impl Fn(u64) + Sync) -> Result<()> {
    if BUSY.swap(true, SeqCst) {
        bail!("It's already downloading.");
    }
    STOP.store(false, SeqCst);
    let done = async {
        std::fs::create_dir_all(dir()).context("Couldn't make a folder for it")?;
        let all = ENGINE.size + MODEL.size;
        let mut before = 0;
        for part in [&ENGINE, &MODEL] {
            if !dir().join(part.name).is_dir() {
                fetch(part, |n| progress((before + n) * 99 / all)).await?;
                tokio::task::spawn_blocking(|| unpack(part)).await??;
            }
            before += part.size;
        }
        progress(100);
        Ok(())
    }
    .await;
    BUSY.store(false, SeqCst);
    done
}

pub fn remove() -> Result<()> {
    if BUSY.load(SeqCst) {
        bail!("It's still downloading.");
    }
    match std::fs::remove_dir_all(dir()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(anyhow!("Couldn't remove all of it. Turn voice off and try again. ({e})")),
        _ => Ok(()),
    }
}

fn archive(p: &Part) -> PathBuf {
    dir().join(format!("{}.part", p.name))
}

async fn fetch(p: &Part, progress: impl Fn(u64) + Sync) -> Result<()> {
    let url = format!("https://github.com/k2-fsa/sherpa-onnx/releases/download/{}/{}.tar.bz2", p.from, p.name);
    let mut tries = 0;
    let mut had = u64::MAX;
    loop {
        match pull(&url, &archive(p), p.size, &progress).await {
            Ok(()) => break,
            Err(e) if STOP.load(SeqCst) => return Err(e),
            Err(e) => {
                let have = std::fs::metadata(archive(p)).map_or(0, |m| m.len());
                // A long download may break off now and then, as long as it gets on.
                tries = if have > had { 0 } else { tries + 1 };
                had = have;
                if tries > 3 {
                    return Err(e);
                }
                tokio::time::sleep(Duration::from_secs(tries + 1)).await;
            }
        }
    }
    let file = archive(p);
    let sum = tokio::task::spawn_blocking(move || checksum(&file)).await??;
    if sum != p.sha256 {
        let _ = std::fs::remove_file(archive(p));
        bail!("The download arrived damaged, so it wasn't used. Try again.");
    }
    Ok(())
}

/// Adds what's missing to `to`.
async fn pull(url: &str, to: &Path, size: u64, progress: &(impl Fn(u64) + Sync)) -> Result<()> {
    use std::io::Write;
    let mut have = std::fs::metadata(to).map_or(0, |m| m.len());
    if have == size {
        return Ok(());
    }
    if have > size {
        std::fs::remove_file(to)?;
        have = 0;
    }
    let lost = || "The download didn't finish. Try again, and it goes on from where it was.";
    let r = crate::provider::http(url).get(url).header("range", format!("bytes={have}-")).send().await.with_context(lost)?;
    if !r.status().is_success() {
        bail!("The download isn't available right now ({}).", r.status());
    }
    if r.status().as_u16() != 206 {
        have = 0;
    }
    let mut f = std::fs::OpenOptions::new().create(true).write(true).append(have > 0).truncate(have == 0).open(to)?;
    let mut body = r.bytes_stream();
    while let Some(part) = body.next().await {
        if STOP.load(SeqCst) {
            bail!("Download stopped.");
        }
        let part = part.with_context(lost)?;
        f.write_all(&part).context("Couldn't save the download. Is the disk full?")?;
        have += part.len() as u64;
        progress(have.min(size));
    }
    if have != size {
        bail!(lost());
    }
    Ok(())
}

fn checksum(file: &Path) -> Result<String> {
    use std::io::Read;
    let (mut f, mut sum, mut buf) = (std::fs::File::open(file)?, digest::Context::new(&digest::SHA256), vec![0; 1 << 20]);
    loop {
        match f.read(&mut buf)? {
            0 => break,
            n => sum.update(&buf[..n]),
        }
    }
    Ok(sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

/// Unpacks beside its place and then moves there, so a half unpacked one never counts.
fn unpack(p: &Part) -> Result<()> {
    let (at, tmp) = (dir().join(p.name), dir().join(format!("{}.new", p.name)));
    let _ = std::fs::remove_dir_all(&tmp);
    let file = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(archive(p))?);
    let full = "Couldn't unpack it. Is the disk full?";
    tar::Archive::new(bzip2::read::BzDecoder::new(file)).unpack(&tmp).context(full)?;
    std::fs::rename(&tmp, &at).context(full)?;
    let _ = std::fs::remove_file(archive(p));
    Ok(())
}

/// A loaded speech model. Loading takes a second or so; after that any number of sentences can
/// be heard with it.
pub struct Model {
    it: *const c_void,
    api: Api,
}

// SAFETY: sherpa-onnx lets different streams be used from different threads, and each `Ear` is
// used by one at a time.
unsafe impl Send for Model {}
unsafe impl Sync for Model {}

impl Model {
    /// `engine` and `model` are the folders that the two parts were unpacked in.
    pub fn load(engine: &Path, model: &Path) -> Result<Arc<Self>> {
        let api = Api::load(&find(engine, &|n| n == LIB).context("the speech engine is missing")?)?;
        let part = |name: &str, end: &str| -> Result<CString> {
            let p = find(model, &|n: &str| n.starts_with(name) && n.ends_with(end)).with_context(|| format!("the speech model has no {name}"))?;
            Ok(CString::new(p.to_str().context("the folder's name can't be used")?)?)
        };
        let (encoder, decoder, joiner, tokens) = (part("encoder", ".onnx")?, part("decoder", ".onnx")?, part("joiner", ".onnx")?, part("tokens", ".txt")?);
        // Speech is one stream, and more threads than this only wait for each other.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4) as i32;
        let none = null();
        let s = Settings {
            sample_rate: RATE,
            feature_dim: 80,
            encoder: encoder.as_ptr(),
            decoder: decoder.as_ptr(),
            joiner: joiner.as_ptr(),
            other_models: [none; 3],
            tokens: tokens.as_ptr(),
            num_threads: threads,
            provider: c"cpu".as_ptr(),
            debug: 0,
            model_type: none,
            modeling_unit: none,
            bpe_vocab: none,
            tokens_buf: none,
            tokens_buf_size: 0,
            more_models: [none; 3],
            decoding_method: c"greedy_search".as_ptr(),
            max_active_paths: 4,
            enable_endpoint: 0,
            rules: [0.0; 3],
            hotwords_file: none,
            hotwords_score: 0.0,
            graph: none,
            max_active: 0,
            rule_fsts: none,
            rule_fars: none,
            blank_penalty: 0.0,
            hotwords_buf: none,
            hotwords_buf_size: 0,
            replacer: [none; 3],
        };
        // SAFETY: every string above outlives the call, which copies them.
        let it = unsafe { (api.create)(&s) };
        if it.is_null() {
            bail!("the speech model couldn't be opened");
        }
        Ok(Arc::new(Self { it, api }))
    }

    pub fn ear(self: &Arc<Self>) -> Ear {
        // SAFETY: `it` is a live recognizer.
        Ear { it: unsafe { (self.api.stream)(self.it) }, model: self.clone() }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        // SAFETY: made by `create`, and every `Ear` that used it is gone.
        unsafe { (self.api.destroy)(self.it) }
    }
}

/// Hears one sentence.
pub struct Ear {
    it: *const c_void,
    model: Arc<Model>,
}

// SAFETY: it's only ever used by the thread that owns it.
unsafe impl Send for Ear {}

impl Ear {
    /// Takes the next bit of 16 kHz sound and works out as much as it can.
    pub fn hear(&mut self, samples: &[f32]) {
        let (api, m) = (&self.model.api, self.model.it);
        // SAFETY: both are live, and the samples are copied.
        unsafe {
            (api.accept)(self.it, RATE, samples.as_ptr(), samples.len() as i32);
            while (api.ready)(m, self.it) != 0 {
                (api.decode)(m, self.it);
            }
        }
    }

    /// The words so far.
    pub fn words(&self) -> String {
        let (api, m) = (&self.model.api, self.model.it);
        // SAFETY: the result is ours until it's handed back, and its text ends in a zero.
        unsafe {
            let r = (api.result)(m, self.it);
            if r.is_null() {
                return String::new();
            }
            let t = if (*r).text.is_null() { String::new() } else { CStr::from_ptr((*r).text).to_string_lossy().trim().to_string() };
            (api.drop_result)(r);
            t
        }
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        // SAFETY: made by `stream`, and the model it belongs to is still there.
        unsafe { (self.model.api.end)(self.it) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn goes_on_with_a_download_that_broke_off() {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/f", door.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut asked = Vec::new();
            for (head, body) in [("206 Partial Content\r\ncontent-length: 10", "01234"), ("206 Partial Content\r\ncontent-length: 5", "56789"), ("200 OK\r\ncontent-length: 10", "abcdefghij")] {
                let (mut s, _) = door.accept().await.unwrap();
                let mut b = [0; 2048];
                let n = s.read(&mut b).await.unwrap();
                asked.push(String::from_utf8_lossy(&b[..n]).lines().find_map(|l| l.strip_prefix("range: ").map(String::from)).unwrap());
                s.write_all(format!("HTTP/1.1 {head}\r\nconnection: close\r\n\r\n{body}").as_bytes()).await.unwrap();
            }
            asked
        });
        let to = std::env::temp_dir().join(format!("skyshot-test-{}", std::process::id()));
        let _ = std::fs::remove_file(&to);
        let seen = std::sync::atomic::AtomicU64::new(0);
        let progress = |n| seen.store(n, SeqCst);
        assert!(pull(&url, &to, 10, &progress).await.is_err());
        pull(&url, &to, 10, &progress).await.unwrap();
        assert_eq!((std::fs::read(&to).unwrap(), seen.load(SeqCst)), (b"0123456789".to_vec(), 10));
        assert_eq!(checksum(&to).unwrap(), "84d89877f0d4041efb6bf91a16f0248f2fd573e6af05c19f96bedb9f882f7882");
        // Already whole: nothing is asked. A server that starts over is taken at its word.
        pull(&url, &to, 10, &progress).await.unwrap();
        std::fs::write(&to, "xx").unwrap();
        pull(&url, &to, 10, &progress).await.unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"abcdefghij");
        assert_eq!(server.await.unwrap(), ["bytes=0-", "bytes=5-", "bytes=2-"]);
        std::fs::remove_file(&to).unwrap();
    }
}
