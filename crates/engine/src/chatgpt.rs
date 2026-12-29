//! Lets people use the ChatGPT plan they already pay for instead of an API key, through OpenAI's
//! own "Sign in with ChatGPT" for open-source apps that run on the user's computer:
//! <https://developers.openai.com/siwc/token-sharing-open-source>. The user signs in and agrees in
//! their own browser. What comes back is kept in the system's key store and goes only to OpenAI.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use parking_lot::Mutex;
use ring::rand::SecureRandom;
use ring::{digest, signature};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

use crate::config::{long_secret, set_long_secret};
use crate::provider::http;

pub const ID: &str = "chatgpt";
/// Who this computer is to OpenAI, and which account it belongs to. No secret in it.
const REGISTRATION: &str = "chatgpt-app";
const ISSUER: &str = "https://auth.openai.com";
const TOKENS: &str = "https://auth.openai.com/api/accounts/oauth/token";
const RESOURCE: &str = "https://api.openai.com/v1";
const PLAN: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
/// The client ID everyone's first sign-in starts with. OpenAI answers with one of our own.
const FIRST: &str = "dynamic_agent_client";
const PATIENCE: Duration = Duration::from_secs(600);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Registration {
    /// Stays the same for as long as SkyShot is on this computer.
    host: String,
    client: String,
    sub: String,
    email: String,
}

impl Registration {
    fn load() -> Self {
        serde_json::from_str(&long_secret(REGISTRATION)).unwrap_or_default()
    }
    fn save(&self) -> Result<()> {
        set_long_secret(REGISTRATION, &serde_json::to_string(self)?)
    }
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    ring::rand::SystemRandom::new().fill(&mut b).expect("the system's random numbers");
    b
}

fn uuid() -> String {
    let mut b = random::<16>();
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("urn:uuid:{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// One try at signing in. Its values are used once.
struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
    redirect: String,
}

impl Attempt {
    fn new(port: u16) -> Self {
        let secret = || B64.encode(random::<32>());
        Attempt { state: secret(), nonce: secret(), verifier: secret(), redirect: format!("http://127.0.0.1:{port}/auth/callback") }
    }

    fn page(&self, r: &Registration) -> String {
        let challenge = B64.encode(digest::digest(&digest::SHA256, self.verifier.as_bytes()));
        let known = !r.client.is_empty();
        let mut q = vec![
            ("client_id", if known { r.client.as_str() } else { FIRST }),
            ("ext_agent_host_id", &r.host),
            ("response_type", "code"),
            ("redirect_uri", &self.redirect),
            ("scope", SCOPES),
            ("resource", RESOURCE),
            ("state", &self.state),
            ("nonce", &self.nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ];
        if !known {
            q.push(("agent_name_hint", "SkyShot"));
        } else if !r.email.is_empty() {
            q.push(("login_hint", &r.email));
        }
        reqwest::Url::parse_with_params("https://auth.openai.com/api/accounts/authorize", q).expect("a valid address").into()
    }

    /// Reads what the browser came back with: the code, and the client ID it belongs to.
    /// `None` when it isn't the answer to this attempt.
    fn answer(&self, target: &str, r: &Registration) -> Option<Result<(String, String)>> {
        let url = reqwest::Url::parse(&format!("http://127.0.0.1{target}")).ok().filter(|u| u.path() == "/auth/callback")?;
        let get = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned()).unwrap_or_default();
        if get("state") != self.state {
            return None;
        }
        let (error, code, client) = (get("error"), get("code"), get("client_id"));
        Some(match () {
            _ if error == "access_denied" => Err(anyhow!("You didn't allow it, so nothing was connected.")),
            _ if !error.is_empty() => Err(anyhow!("ChatGPT couldn't sign you in ({}).", error.chars().take(80).collect::<String>())),
            _ if code.is_empty() => Err(anyhow!("ChatGPT's answer was incomplete. Try again.")),
            _ if r.client.is_empty() && (client.is_empty() || client == FIRST) => Err(anyhow!("ChatGPT didn't finish registering SkyShot. Try again.")),
            _ if !r.client.is_empty() && !client.is_empty() && client != r.client => Err(anyhow!("That answer was for a different app. Try again.")),
            _ => Ok((code, if r.client.is_empty() { client } else { r.client.clone() })),
        })
    }
}

/// The name of an OAuth error, however it is wrapped.
fn code_of(v: &Value) -> String {
    v["error"]["code"].as_str().or(v["error"].as_str()).or(v["code"].as_str()).unwrap_or("").to_string()
}

/// Refused for good, unlike a network that is down.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "ChatGPT refused the sign-in ({}).", self.0)
    }
}

impl std::error::Error for Refused {}

async fn post(url: &str, fields: &[(&str, &str)]) -> Result<Value> {
    let form = reqwest::Url::parse_with_params("http://x/", fields)?;
    let r = http(url)
        .post(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(form.query().unwrap_or("").to_string())
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| anyhow!("Couldn't reach ChatGPT. Check your internet connection"))?;
    let status = r.status();
    let v: Value = serde_json::from_str(&r.text().await?).unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(v);
    }
    let code = code_of(&v);
    if status.is_client_error() && status.as_u16() != 429 && !code.is_empty() {
        return Err(Refused(code).into());
    }
    bail!("Couldn't reach ChatGPT: it returned an error ({status})")
}

/// Checks that OpenAI signed this ID token, for us, for this attempt. Gives back who it is.
fn identity(token: &str, keys: &Value, client: &str, nonce: &str, now: u64) -> Result<(String, String)> {
    let part = |s: &str| -> Option<Value> { serde_json::from_slice(&B64.decode(s).ok()?).ok() };
    let check = || -> Option<(String, String)> {
        let (signed, sig) = token.rsplit_once('.')?;
        let (head, claims) = signed.split_once('.')?;
        let (head, claims) = (part(head)?, part(claims)?);
        if head["alg"] != "RS256" {
            return None;
        }
        let key = keys["keys"].as_array()?.iter().find(|k| k["kty"] == "RSA" && k["kid"] == head["kid"])?;
        let (n, e) = (B64.decode(key["n"].as_str()?).ok()?, B64.decode(key["e"].as_str()?).ok()?);
        signature::RsaPublicKeyComponents { n: &n, e: &e }
            .verify(&signature::RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &B64.decode(sig).ok()?)
            .ok()?;
        let ours = claims["aud"] == client || claims["aud"].as_array().is_some_and(|a| a.iter().any(|x| x == client));
        // A minute's grace, because clocks differ.
        let fresh = claims["exp"].as_u64()? + 60 > now;
        let sub = claims["sub"].as_str().filter(|s| !s.is_empty())?;
        (ours && fresh && claims["iss"] == ISSUER && claims["nonce"] == nonce).then(|| (sub.into(), claims["email"].as_str().unwrap_or("").into()))
    };
    check().ok_or_else(|| anyhow!("Couldn't confirm that the answer came from ChatGPT, so nothing was connected."))
}

/// The pass for the next hour, and when to get a new one.
fn pass() -> &'static tokio::sync::Mutex<Option<(String, Instant)>> {
    static P: OnceLock<tokio::sync::Mutex<Option<(String, Instant)>>> = OnceLock::new();
    P.get_or_init(Default::default)
}

fn lifetime(v: &Value) -> Instant {
    let s = v["expires_in"].as_u64().unwrap_or(3600);
    Instant::now() + Duration::from_secs(s.saturating_sub(180).max(30))
}

pub const SIGNED_OUT: &str = "ChatGPT ended this sign-in. Sign in again in Settings.";

/// A pass that works now. `refused` is one that OpenAI just turned down.
pub async fn token(refused: Option<&str>) -> Result<String> {
    // Held throughout: each renewal replaces the last one, so two at once would undo each other.
    let mut held = pass().lock().await;
    if let Some((t, until)) = held.as_ref() {
        if *until > Instant::now() && refused != Some(t) {
            return Ok(t.clone());
        }
    }
    let (renewal, r) = (long_secret(ID), Registration::load());
    if renewal.is_empty() || r.client.is_empty() {
        bail!("Sign in to ChatGPT in Settings.");
    }
    let sent = post(TOKENS, &[("grant_type", "refresh_token"), ("client_id", &r.client), ("refresh_token", &renewal), ("resource", RESOURCE)]).await;
    let v = match sent {
        Ok(v) => v,
        Err(e) if e.is::<Refused>() => {
            *held = None;
            // Only if it's still the one that was refused.
            if long_secret(ID) == renewal {
                let _ = set_long_secret(ID, "");
            }
            bail!(SIGNED_OUT);
        }
        Err(e) => return Err(e),
    };
    let access = v["access_token"].as_str().context("Unexpected reply from ChatGPT")?.to_string();
    if let Some(next) = v["refresh_token"].as_str() {
        set_long_secret(ID, next)?;
    }
    *held = Some((access.clone(), lifetime(&v)));
    Ok(access)
}

fn waiting() -> &'static Mutex<Option<oneshot::Sender<()>>> {
    static W: OnceLock<Mutex<Option<oneshot::Sender<()>>>> = OnceLock::new();
    W.get_or_init(Default::default)
}

/// Gives up on a sign-in that is waiting for the browser.
pub fn cancel() {
    waiting().lock().take();
}

/// Opens ChatGPT's page with `open`, and waits for the user to agree there.
pub async fn sign_in(open: impl FnOnce(&str) -> Result<()>) -> Result<()> {
    let (tx, stopped) = oneshot::channel();
    // A second click starts over, in case the first tab was closed.
    *waiting().lock() = Some(tx);
    let mut r = Registration::load();
    if r.host.is_empty() {
        r.host = uuid();
        r.save()?;
    }
    let door = TcpListener::bind("127.0.0.1:0").await.context("Couldn't get ready for ChatGPT's answer")?;
    let attempt = Attempt::new(door.local_addr()?.port());
    open(&attempt.page(&r))?;
    let came = tokio::select! {
        a = listen(&door, &attempt, &r) => a,
        _ = stopped => Err(anyhow!("Sign-in was cancelled.")),
        _ = tokio::time::sleep(PATIENCE) => Err(anyhow!("Nothing came back from the browser. Try again.")),
    };
    let (code, client) = match came {
        Ok(c) => c,
        Err(e) => {
            // OpenAI may no longer know this registration. The next try makes a new one.
            if !r.client.is_empty() {
                Registration { host: r.host, ..Default::default() }.save()?;
            }
            return Err(e);
        }
    };
    let v = post(
        TOKENS,
        &[("grant_type", "authorization_code"), ("client_id", &client), ("code", &code), ("code_verifier", &attempt.verifier), ("redirect_uri", &attempt.redirect), ("resource", RESOURCE)],
    )
    .await?;
    let keys = http(ISSUER).get(format!("{ISSUER}/.well-known/jwks.json")).timeout(Duration::from_secs(15)).send().await?.json::<Value>().await?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let (sub, email) = identity(v["id_token"].as_str().unwrap_or(""), &keys, &client, &attempt.nonce, now)?;
    if !r.sub.is_empty() && r.sub != sub {
        Registration { host: r.host, ..Default::default() }.save()?;
        bail!("That was a different ChatGPT account. Press Continue with ChatGPT once more to use it.");
    }
    Registration { client, sub, email, ..r }.save()?;
    if !v["scope"].as_str().unwrap_or("").split(' ').any(|s| s == PLAN) {
        bail!("You signed in, but didn't allow SkyShot to use your ChatGPT plan. Try again, or add an API key instead.");
    }
    let (access, renewal) = (v["access_token"].as_str().unwrap_or(""), v["refresh_token"].as_str().unwrap_or(""));
    if access.is_empty() || renewal.is_empty() {
        bail!("ChatGPT's answer was incomplete. Try again.");
    }
    let mut held = pass().lock().await;
    set_long_secret(ID, renewal)?;
    *held = Some((access.into(), lifetime(&v)));
    Ok(())
}

async fn listen(door: &TcpListener, attempt: &Attempt, r: &Registration) -> Result<(String, String)> {
    loop {
        let (mut s, _) = door.accept().await?;
        let mut buf = Vec::new();
        let mut tmp = [0; 2048];
        // A browser may open a connection early and say nothing on it.
        let _ = tokio::time::timeout(Duration::from_secs(3), async {
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 32_000 {
                match s.read(&mut tmp).await {
                    Ok(n) if n > 0 => buf.extend_from_slice(&tmp[..n]),
                    _ => break,
                }
            }
        })
        .await;
        let text = String::from_utf8_lossy(&buf);
        let target = text.strip_prefix("GET ").and_then(|t| t.split(' ').next()).unwrap_or("");
        let answer = attempt.answer(target, r);
        let (status, words) = match &answer {
            Some(Ok(_)) => ("200 OK", "All set. You can close this tab and go back to SkyShot."),
            Some(Err(_)) => ("200 OK", "That didn't work. Go back to SkyShot to try again."),
            None => ("404 Not Found", "Nothing here."),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>SkyShot</title><body style=\"font:17px system-ui;display:grid;place-items:center;height:90vh;margin:0\"><p>{words}</p>");
        let _ = s.write_all(format!("HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncache-control: no-store\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{page}", page.len()).as_bytes()).await;
        let _ = s.shutdown().await;
        if let Some(a) = answer {
            return a;
        }
    }
}

/// Forgets the sign-in here and asks OpenAI to end it. The registration stays, as OpenAI asks.
pub async fn sign_out() -> Result<()> {
    cancel();
    let mut held = pass().lock().await;
    let (renewal, r) = (long_secret(ID), Registration::load());
    *held = None;
    set_long_secret(ID, "")?;
    if !renewal.is_empty() {
        post("https://auth.openai.com/api/accounts/oauth/revoke", &[("token", &renewal), ("token_type_hint", "refresh_token"), ("client_id", &r.client)])
            .await
            .map_err(|_| anyhow!("Signed out here, but ChatGPT didn't confirm it. You can also disconnect SkyShot in ChatGPT's settings."))?;
    }
    Ok(())
}

/// Whose plan it is, to show in Settings.
pub fn account() -> String {
    Registration::load().email
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(page: &str) -> std::collections::HashMap<String, String> {
        reqwest::Url::parse(page).unwrap().query_pairs().into_owned().collect()
    }

    #[test]
    fn asks_the_way_openai_wants() {
        let a = Attempt::new(1455);
        let new = Registration { host: uuid(), ..Default::default() };
        let q = query(&a.page(&new));
        assert_eq!((q["client_id"].as_str(), q["agent_name_hint"].as_str()), (FIRST, "SkyShot"));
        assert_eq!((q["redirect_uri"].as_str(), q["code_challenge"].len()), ("http://127.0.0.1:1455/auth/callback", 43));
        assert!(q["scope"].contains(PLAN) && !q.contains_key("login_hint") && a.verifier.len() == 43);
        // The second time it's known by its own ID, and its name isn't sent again.
        let q = query(&a.page(&Registration { client: "oaiapp_1".into(), email: "a+b@example.com".into(), ..new.clone() }));
        assert_eq!((q["client_id"].as_str(), q["login_hint"].as_str()), ("oaiapp_1", "a+b@example.com"));
        assert!(!q.contains_key("agent_name_hint"));
        assert_eq!((new.host.len(), new.host.as_bytes()[23]), (45, b'4'));
    }

    #[test]
    fn takes_only_the_answer_it_is_waiting_for() {
        let a = Attempt::new(1);
        let (new, known) = (Registration::default(), Registration { client: "oaiapp_1".into(), ..Default::default() });
        let at = |q: &str| format!("/auth/callback?state={}&{q}", a.state);
        assert!(a.answer("/favicon.ico", &new).is_none());
        assert!(a.answer("/auth/callback?state=wrong&code=c&client_id=x", &new).is_none());
        assert!(a.answer("/auth/callback?code=c&client_id=x", &new).is_none());
        assert_eq!(a.answer(&at("code=c&client_id=oaiapp_9"), &new).unwrap().unwrap(), ("c".into(), "oaiapp_9".into()));
        assert_eq!(a.answer(&at("code=c"), &known).unwrap().unwrap(), ("c".into(), "oaiapp_1".into()));
        for (q, r) in [("error=access_denied", &new), ("code=c", &new), ("code=c&client_id=dynamic_agent_client", &new), ("code=c&client_id=other", &known), ("", &known)] {
            assert!(a.answer(&at(q), r).unwrap().is_err(), "{q}");
        }
    }

    /// Signed with a key made for this test only.
    #[test]
    fn trusts_only_what_openai_signed_for_us() {
        let t: Value = serde_json::from_str(include_str!("../tests/id_token.json")).unwrap();
        let token = t["token"].as_str().unwrap();
        let who = |token: &str, client: &str, nonce: &str, now: u64| identity(token, &t["keys"], client, nonce, now);
        assert_eq!(who(token, "oaiapp_1", "n1", 1000).unwrap(), ("user-1".into(), "a@example.com".into()));
        assert!(who(token, "oaiapp_2", "n1", 1000).is_err());
        assert!(who(token, "oaiapp_1", "n2", 1000).is_err());
        assert!(who(token, "oaiapp_1", "n1", 9_000_000_000).is_err());
        let (head, rest) = token.split_once('.').unwrap();
        let (_, sig) = rest.split_once('.').unwrap();
        let forged = B64.encode(r#"{"iss":"https://auth.openai.com","aud":"oaiapp_1","nonce":"n1","sub":"someone-else","exp":4000000000}"#);
        assert!(who(&format!("{head}.{forged}.{sig}"), "oaiapp_1", "n1", 1000).is_err());
        let plain = B64.encode(r#"{"alg":"none","kid":"k1"}"#);
        assert!(who(&format!("{plain}.{forged}."), "oaiapp_1", "n1", 1000).is_err());
        assert!(who("", "oaiapp_1", "n1", 1000).is_err());
    }

    #[tokio::test]
    async fn hears_the_browser_come_back() {
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = door.local_addr().unwrap().port();
        let a = Attempt::new(port);
        let (good, bad) = (format!("{}?state={}&code=c1&client_id=oaiapp_1", a.redirect, a.state), format!("{}?state=x&code=c0&client_id=y", a.redirect));
        let browser = tokio::spawn(async move {
            let _early = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            drop(_early);
            let no = http(&bad).get(bad.as_str()).send().await.unwrap().status().as_u16();
            (no, http(&good).get(good.as_str()).send().await.unwrap().text().await.unwrap())
        });
        assert_eq!(listen(&door, &a, &Registration::default()).await.unwrap(), ("c1".into(), "oaiapp_1".into()));
        let (no, page) = browser.await.unwrap();
        assert!(no == 404 && page.contains("All set") && !page.contains("c1"));
    }
}
