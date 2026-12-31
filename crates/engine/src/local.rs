//! Turns speech into words on this computer, while the user is still talking. Nothing is sent
//! anywhere. It uses Telegram's TinyASR, see `crates/tinyasr`. Its models are fetched only when
//! the user asks for one, so SkyShot itself stays small.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::StreamExt;
use ring::digest;
use serde::Serialize;
use tinyasr::direct::{Live, Recognizer};

/// What `Config::stt_provider` says for this computer.
pub const ID: &str = "local";

/// One download, for the languages in it.
struct Pack {
    name: &'static str,
    size: u64,
    sha256: &'static str,
    /// The model's code for each, and what people call it.
    langs: &'static [(&'static str, &'static str)],
}

const FROM: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models";

const PACKS: &[Pack] = &[
    Pack { name: "en-es-it-pt", size: 32_201_841, sha256: "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", langs: &[("en", "English"), ("es", "Spanish"), ("it", "Italian"), ("pt", "Portuguese")] },
    Pack { name: "en-ru-uk", size: 33_400_935, sha256: "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", langs: &[("ru", "Russian"), ("uk", "Ukrainian")] },
    Pack { name: "hi-mr-ur", size: 31_845_582, sha256: "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed", langs: &[("hi", "Hindi"), ("mr", "Marathi"), ("ur", "Urdu")] },
    Pack { name: "fr-de", size: 32_274_593, sha256: "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", langs: &[("fr", "French"), ("de", "German")] },
    Pack { name: "ar", size: 31_288_180, sha256: "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3", langs: &[("ar", "Arabic"), ("ar-EG", "Arabic (Egypt)"), ("ar-Levantine", "Arabic (Levant)"), ("ar-Gulf", "Arabic (Gulf)"), ("ar-IQ", "Arabic (Iraq)"), ("ar-MA", "Arabic (Morocco)"), ("ar-DZ", "Arabic (Algeria)"), ("ar-TN", "Arabic (Tunisia)"), ("ar-LY", "Arabic (Libya)"), ("ar-SD", "Arabic (Sudan)"), ("ar-YE", "Arabic (Yemen)"), ("ar-MR", "Arabic (Mauritania)")] },
    Pack { name: "zh", size: 37_248_428, sha256: "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59", langs: &[("zh-Hans", "Chinese (Simplified)"), ("zh-Hant", "Chinese (Traditional)")] },
    Pack { name: "yue", size: 39_728_127, sha256: "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e", langs: &[("yue", "Cantonese")] },
    Pack { name: "ja", size: 38_764_152, sha256: "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", langs: &[("ja", "Japanese")] },
    Pack { name: "ko", size: 37_771_646, sha256: "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", langs: &[("ko", "Korean")] },
    Pack { name: "vi", size: 36_794_068, sha256: "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe", langs: &[("vi", "Vietnamese")] },
    Pack { name: "id-ms", size: 31_307_736, sha256: "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac", langs: &[("id", "Indonesian"), ("ms", "Malay")] },
    Pack { name: "th-lo", size: 36_804_870, sha256: "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8", langs: &[("th", "Thai"), ("lo", "Lao")] },
    Pack { name: "my", size: 35_838_550, sha256: "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce", langs: &[("my", "Burmese")] },
    Pack { name: "en-km", size: 30_127_841, sha256: "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590", langs: &[("km", "Khmer")] },
    Pack { name: "bn", size: 35_834_382, sha256: "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", langs: &[("bn", "Bengali")] },
    Pack { name: "gu-bn-pa-si-or-as", size: 38_290_793, sha256: "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d", langs: &[("gu", "Gujarati"), ("pa", "Punjabi"), ("si", "Sinhala"), ("or", "Odia"), ("as", "Assamese")] },
    Pack { name: "ta-te-kn-ml", size: 38_749_394, sha256: "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853", langs: &[("ta", "Tamil"), ("te", "Telugu"), ("kn", "Kannada"), ("ml", "Malayalam")] },
    Pack { name: "nl-sv-no-da-is-af", size: 38_278_216, sha256: "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", langs: &[("nl", "Dutch"), ("sv", "Swedish"), ("no-Bokmål", "Norwegian (Bokmål)"), ("no-Nynorsk", "Norwegian (Nynorsk)"), ("da", "Danish"), ("is", "Icelandic"), ("af", "Afrikaans")] },
    Pack { name: "pl-cs-sk", size: 31_813_763, sha256: "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd", langs: &[("pl", "Polish"), ("cs", "Czech"), ("sk", "Slovak")] },
    Pack { name: "bg-sr-hr-bs-sl-mk", size: 36_792_910, sha256: "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189", langs: &[("bg", "Bulgarian"), ("sr", "Serbian (Cyrillic)"), ("sr_latn", "Serbian (Latin)"), ("hr", "Croatian"), ("bs", "Bosnian"), ("sl", "Slovenian"), ("mk", "Macedonian")] },
    Pack { name: "hu-fi-et", size: 37_774_766, sha256: "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", langs: &[("hu", "Hungarian"), ("fi", "Finnish"), ("et", "Estonian")] },
    Pack { name: "lt-lv", size: 36_807_639, sha256: "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991", langs: &[("lt", "Lithuanian"), ("lv", "Latvian")] },
    Pack { name: "ro-sq", size: 36_809_390, sha256: "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", langs: &[("ro", "Romanian"), ("sq", "Albanian")] },
    Pack { name: "el", size: 35_845_004, sha256: "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", langs: &[("el", "Greek")] },
    Pack { name: "tr-az", size: 31_313_496, sha256: "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78", langs: &[("tr", "Turkish"), ("az", "Azerbaijani")] },
    Pack { name: "fa", size: 35_815_690, sha256: "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f", langs: &[("fa", "Persian")] },
    Pack { name: "he", size: 37_799_563, sha256: "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", langs: &[("he", "Hebrew")] },
    Pack { name: "ka-hy", size: 36_813_389, sha256: "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b", langs: &[("ka", "Georgian"), ("hy", "Armenian")] },
    Pack { name: "ku", size: 36_787_158, sha256: "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8", langs: &[("ku-Kurmanji", "Kurdish (Kurmanji)"), ("ku-Sorani", "Kurdish (Sorani)")] },
    Pack { name: "kk-ky", size: 37_766_858, sha256: "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12", langs: &[("kk", "Kazakh"), ("ky", "Kyrgyz")] },
    Pack { name: "uz", size: 34_192_838, sha256: "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546", langs: &[("uz-Latn", "Uzbek (Latin)"), ("uz-Cyrl", "Uzbek (Cyrillic)")] },
    Pack { name: "tt-ba", size: 37_754_681, sha256: "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052", langs: &[("tt", "Tatar"), ("ba", "Bashkir")] },
    Pack { name: "tg", size: 36_742_394, sha256: "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69", langs: &[("tg", "Tajik")] },
    Pack { name: "tk", size: 36_778_359, sha256: "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967", langs: &[("tk", "Turkmen")] },
    Pack { name: "mn", size: 36_715_471, sha256: "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295", langs: &[("mn", "Mongolian")] },
    Pack { name: "be", size: 36_771_925, sha256: "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744", langs: &[("be", "Belarusian")] },
    Pack { name: "am", size: 36_730_123, sha256: "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827", langs: &[("am", "Amharic")] },
];

fn pack(lang: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.langs.iter().any(|(c, _)| *c == lang))
}

#[derive(Serialize)]
pub struct Language {
    code: &'static str,
    name: &'static str,
    /// The size of its download in MB.
    size: u64,
    /// It's on this computer already.
    here: bool,
}

/// Every language there is, by name.
pub fn languages() -> Vec<Language> {
    let of = |p: &'static Pack| {
        let here = file(p).is_file();
        p.langs.iter().map(move |(code, name)| Language { code, name, size: p.size / 1_000_000, here })
    };
    let mut all: Vec<_> = PACKS.iter().flat_map(of).collect();
    all.sort_by_key(|l| l.name);
    all
}

fn dir() -> PathBuf {
    match std::env::var_os("SKYSHOT_CONFIG_DIR") {
        Some(d) => PathBuf::from(d).join("speech"),
        None => crate::sys::data_dir().join("speech"),
    }
}

fn file(p: &Pack) -> PathBuf {
    dir().join(format!("{}.tzf", p.name))
}

pub fn installed(lang: &str) -> bool {
    pack(lang).is_some_and(|p| file(p).is_file())
}

/// Opens what was fetched.
pub fn load(lang: &str) -> Result<Model> {
    Model::load(&file(pack(lang).context("SkyShot doesn't know that language")?), lang)
}

/// Clears away the bigger speech model that SkyShot used up to 3.3.0.
pub fn tidy() {
    for f in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with("sherpa-onnx-") {
            let _ = if f.path().is_dir() { std::fs::remove_dir_all(f.path()) } else { std::fs::remove_file(f.path()) };
        }
    }
}

static STOP: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Gives up on a download. What has come in stays, so the next try goes on from there.
pub fn cancel() {
    STOP.store(true, SeqCst);
}

/// Fetches a language, checks it and unpacks it. `progress` gets percents.
pub async fn install(lang: &str, progress: impl Fn(u64) + Sync) -> Result<()> {
    let p = pack(lang).context("SkyShot doesn't know that language")?;
    if BUSY.swap(true, SeqCst) {
        bail!("Another language is still downloading.");
    }
    STOP.store(false, SeqCst);
    let done = async {
        std::fs::create_dir_all(dir()).context("Couldn't make a folder for it")?;
        if !file(p).is_file() {
            fetch(p, |n| progress(n * 99 / p.size)).await?;
            tokio::task::spawn_blocking(|| unpack(&archive(p), &file(p))).await??;
        }
        progress(100);
        Ok(())
    }
    .await;
    BUSY.store(false, SeqCst);
    done
}

/// Takes a language off this computer, with those that came in the same download.
pub fn remove(lang: &str) -> Result<()> {
    if BUSY.load(SeqCst) {
        bail!("A language is still downloading.");
    }
    match pack(lang).map(|p| std::fs::remove_file(file(p))) {
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(anyhow!("Couldn't remove it. Turn voice off and try again. ({e})")),
        _ => Ok(()),
    }
}

fn archive(p: &Pack) -> PathBuf {
    dir().join(format!("{}.part", p.name))
}

async fn fetch(p: &Pack, progress: impl Fn(u64) + Sync) -> Result<()> {
    let url = format!("{FROM}/{}.tzf.gz", p.name);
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
fn unpack(from: &Path, to: &Path) -> Result<()> {
    let tmp = to.with_extension("new");
    let full = "Couldn't unpack it. Is the disk full?";
    let mut out = std::fs::File::create(&tmp).context(full)?;
    std::io::copy(&mut flate2::read::GzDecoder::new(std::fs::File::open(from)?), &mut out).context(full)?;
    drop(out);
    std::fs::rename(&tmp, to).context(full)?;
    let _ = std::fs::remove_file(from);
    Ok(())
}

/// A loaded speech model. Any number of sentences can be heard with it.
pub struct Model(Recognizer);

impl Model {
    pub fn load(file: &Path, lang: &str) -> Result<Self> {
        // More threads than this only wait for each other.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4);
        Ok(Self(Recognizer::load(file, lang, threads).map_err(|e| anyhow!(e))?))
    }

    /// Names that are likely to come up, the likeliest first.
    pub fn expect(&mut self, names: &[String]) {
        self.0.expect(&names.iter().map(String::as_str).collect::<Vec<_>>());
    }

    pub fn ear(&self) -> Ear<'_> {
        // It misses a word that comes out of nowhere.
        let mut e = Ear { of: &self.0, live: self.0.live(), all: Vec::new() };
        e.hear(&QUIET);
        e
    }
}

const QUIET: [f32; 4800] = [0.0; 4800];

/// Hears one sentence.
pub struct Ear<'m> {
    of: &'m Recognizer,
    live: Live<'m>,
    all: Vec<f32>,
}

impl Ear<'_> {
    /// Takes the next bit of 16 kHz sound. True when it brought more words.
    pub fn hear(&mut self, samples: &[f32]) -> bool {
        self.all.extend_from_slice(samples);
        self.live.hear(samples)
    }

    /// The words so far, at a glance.
    pub fn words(&self) -> String {
        self.live.words()
    }

    /// The words so far, listened to once more from the start. That takes a few hundredths of a
    /// second and gets more of them right.
    pub fn sure(&self) -> String {
        self.of.whole(&[&self.all[..], &QUIET].concat())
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

    #[test]
    fn every_language_has_one_download() {
        let mut codes: Vec<_> = PACKS.iter().flat_map(|p| p.langs).map(|(c, _)| *c).collect();
        let n = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!((codes.len(), n), (n, languages().len()));
        assert!(PACKS.iter().all(|p| p.sha256.len() == 64 && (30_000_000..41_000_000).contains(&p.size)));
        assert_eq!(pack("en").unwrap().name, "en-es-it-pt");
    }

    #[test]
    fn unpacks_whole_or_not_at_all() {
        use std::io::Write;
        let at = std::env::temp_dir().join(format!("skyshot-unpack-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        let (from, to) = (at.join("x.part"), at.join("x.tzf"));
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(&[7; 50_000]).unwrap();
        let z = z.finish().unwrap();
        std::fs::write(&from, &z[..z.len() / 2]).unwrap();
        assert!(unpack(&from, &to).is_err() && !to.exists() && from.exists());
        std::fs::write(&from, &z).unwrap();
        unpack(&from, &to).unwrap();
        assert!(std::fs::read(&to).unwrap() == [7; 50_000] && !from.exists());
        std::fs::remove_dir_all(&at).unwrap();
    }
}
