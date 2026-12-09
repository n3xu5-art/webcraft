//! The OpenID Connect side of sign-in (WC-24b, `docs/design.md` §20.1): finding a provider, building the address people are sent
//! to, and turning a code into a verified person.
//!
//! **None of the protocol is written here.** Discovery, the PKCE challenge, the token exchange and the ID token's checks (signature
//! with a key from the provider's key set, `iss`, `aud`, `exp` and the nonce; RS256 and ES256 only) are the `openidconnect` crate's.
//! What is here is the HTTP it asks for ([`Http`], the crate's `SyncHttpClient` over the workspace's ureq 3, no redirects, a 10 s
//! limit, a bounded body), the environment variables, and the policy around it (https endpoints only, keys refreshed at most once a
//! minute when a token names a key the set doesn't have).
//!
//! **Secrets never leave this module in a message.** A failure is a [`Fault`], a word; the crate's own error text (which can carry a
//! provider's reply) is dropped, and the client secret, the code, the state, the nonce and the tokens are in no sentence.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use openidconnect::core::{CoreClient, CoreIdTokenVerifier, CoreJsonWebKeySet, CoreJwsSigningAlgorithm, CoreProviderMetadata, CoreResponseType};
use openidconnect::url::Url;
use openidconnect::{
    AuthenticationFlow, AuthorizationCode, ClaimsVerificationError, ClientId, ClientSecret, CsrfToken, HttpRequest, HttpResponse, IssuerUrl, Nonce,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, SignatureVerificationError, SyncHttpClient, TokenResponse,
};
use webcraft_model::{PERSON_NAME_CHARS, Provider as Declared, ProviderKind};

use crate::ServeError;

/// How long one request to a provider may take.
const REQUEST_TIME: Duration = Duration::from_secs(10);
/// The most bytes of a provider's answer that are read.
const MAX_ANSWER: u64 = 1024 * 1024;
/// How soon after the last refresh the key set is fetched again for a key it doesn't have.
const KEYS_REFRESH: Duration = Duration::from_secs(60);
/// The longest `sub` taken (OpenID Connect Core §2: at most 255 characters).
const MAX_SUB: usize = 255;

/// Why a sign-in can't go on, as a word. Never the crate's error, a provider's reply or any value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The provider couldn't be reached or didn't answer in time.
    Unreachable,
    /// The provider refused the code.
    Rejected,
    /// The provider's answer had no ID token.
    NoIdToken,
    /// The ID token failed a check: signature, issuer, audience, expiry or nonce.
    Invalid,
    /// The ID token had no usable `sub`.
    NoSubject,
}

impl Fault {
    /// What the one log line says.
    pub fn word(self) -> &'static str {
        match self {
            Fault::Unreachable => "the provider couldn't be reached",
            Fault::Rejected => "the provider refused the code",
            Fault::NoIdToken => "the provider sent no ID token",
            Fault::Invalid => "the ID token failed a check",
            Fault::NoSubject => "the ID token had no usable subject",
        }
    }
}

/// The error of [`Http`]: a word, so a provider's reply can't end up in a message.
#[derive(Debug)]
pub struct HttpFault(&'static str);

impl std::fmt::Display for HttpFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for HttpFault {}

/// The `openidconnect` crate's HTTP client, over ureq 3. Blocking: every call is made inside `spawn_blocking`.
pub struct Http {
    agent: ureq::Agent,
    /// `(from, to)` origins: a request to `from` is sent to `to`. Empty in production. The tests' stand-in provider has an `https://`
    /// issuer (the model refuses anything else) and listens on a loopback port, and this is how a request finds it.
    rewrite: Vec<(String, String)>,
}

impl Http {
    pub fn new(rewrite: Vec<(String, String)>) -> Result<Self, ServeError> {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(REQUEST_TIME))
            // A redirect is the one way a provider's address could send a request somewhere it wasn't meant to go: none is followed.
            .max_redirects(0)
            // The token endpoint answers a refused code with a 400 and a body the crate reads.
            .http_status_as_error(false)
            .build();
        Ok(Self { agent: ureq::Agent::new_with_config(config), rewrite })
    }

    fn origin_of(uri: &str) -> &str {
        let after = uri.find("://").map_or(0, |i| i + 3);
        match uri[after..].find(['/', '?', '#']) {
            Some(end) => &uri[..after + end],
            None => uri,
        }
    }

    /// The address a request is really sent to, and whether plain `http://` is allowed for it: only for a rewritten address or one of
    /// the places a rewrite sends to (a provider's own addresses, in the tests' stand-in, are on that loopback port).
    fn target(&self, uri: &str) -> (String, bool) {
        let origin = Self::origin_of(uri);
        match self.rewrite.iter().find(|(from, _)| from == origin) {
            Some((_, to)) => (format!("{to}{}", &uri[origin.len()..]), true),
            None => (uri.to_owned(), self.rewrite.iter().any(|(_, to)| to == origin)),
        }
    }
}

impl SyncHttpClient for Http {
    type Error = HttpFault;

    fn call(&self, request: HttpRequest) -> Result<HttpResponse, HttpFault> {
        let (mut parts, body) = request.into_parts();
        let (target, loose) = self.target(&parts.uri.to_string());
        if !loose && !target.starts_with("https://") {
            return Err(HttpFault("a provider's address isn't https"));
        }
        parts.uri = target.parse().map_err(|_| HttpFault("a provider's address isn't one"))?;
        let response = self.agent.run(ureq::http::Request::from_parts(parts, body)).map_err(|_| HttpFault("the provider didn't answer"))?;
        let (parts, mut body) = response.into_parts();
        let bytes = body.with_config().limit(MAX_ANSWER).read_to_vec().map_err(|_| HttpFault("the provider's answer couldn't be read"))?;
        Ok(ureq::http::Response::from_parts(parts, bytes))
    }
}

/// The variable a provider's client id is read from: `WEBCRAFT_AUTH_<ID>_CLIENT_ID`, the id upper case and `-` as `_`.
pub fn client_id_variable(id: &str) -> String {
    format!("WEBCRAFT_AUTH_{}_CLIENT_ID", variable_part(id))
}

/// The variable a provider's client secret is read from.
pub fn secret_variable(id: &str) -> String {
    format!("WEBCRAFT_AUTH_{}_SECRET", variable_part(id))
}

fn variable_part(id: &str) -> String {
    id.chars().map(|c| if c == '-' { '_' } else { c.to_ascii_uppercase() }).collect()
}

/// The key set last fetched, and when it was last *refreshed* (the fetch at start is not a refresh).
struct Keys {
    set: CoreJsonWebKeySet,
    refreshed: Option<Instant>,
}

/// What a verified ID token says about a person: all that is kept of it.
pub struct Identity {
    pub sub: String,
    pub name: Option<String>,
}

/// One sign-in provider, found and ready.
pub struct Provider {
    pub id: String,
    pub label: String,
    /// The issuer as the site file gives it: part of a person's id.
    pub issuer: String,
    metadata: CoreProviderMetadata,
    keys: Mutex<Keys>,
    client_id: ClientId,
    client_secret: ClientSecret,
    redirect: RedirectUrl,
    pub sign_ins: std::sync::atomic::AtomicU64,
    pub refused: std::sync::atomic::AtomicU64,
}

fn endpoint_ok(url: &Url, loose: bool) -> bool {
    url.scheme() == "https" || (loose && url.scheme() == "http")
}

impl Provider {
    /// The client id and secret of `declared`, from the environment through `get`. A provider that is missing one is refused with a
    /// sentence that names the variable and never a value; so is GitHub, which is WC-24e.
    pub fn credentials(declared: &Declared, get: &dyn Fn(&str) -> Option<String>) -> Result<(String, String), ServeError> {
        if matches!(declared.kind, ProviderKind::Github) {
            return Err(ServeError::new(format!(
                "the sign-in provider {:?} is GitHub, which webcraft-cli serve can't sign people in with yet (WC-24e)",
                declared.id
            )));
        }
        let read = |name: String| {
            get(&name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| ServeError::new(format!("the sign-in provider {:?} needs {name} set in the environment", declared.id)))
        };
        Ok((read(client_id_variable(&declared.id))?, read(secret_variable(&declared.id))?))
    }

    /// Fetches the provider's discovery document and its key set (each request has 10 s), and checks that the addresses it names are
    /// https. Blocking: call it inside `spawn_blocking`.
    pub fn discover(declared: &Declared, (client_id, secret): (String, String), redirect: &str, http: &Http) -> Result<Self, ServeError> {
        let issuer = declared.issuer().unwrap_or_default().to_owned();
        let failed = || {
            ServeError::new(format!(
                "the sign-in provider {:?} couldn't be found: its discovery document and keys couldn't be fetched as OpenID Connect",
                declared.id
            ))
        };
        let metadata = CoreProviderMetadata::discover(&IssuerUrl::new(issuer.clone()).map_err(|_| failed())?, http).map_err(|_| failed())?;
        let loose = !http.rewrite.is_empty();
        let https = endpoint_ok(metadata.authorization_endpoint().url(), loose)
            && metadata.token_endpoint().is_some_and(|t| endpoint_ok(t.url(), loose))
            && endpoint_ok(metadata.jwks_uri().url(), loose);
        if !https {
            return Err(ServeError::new(format!("the sign-in provider {:?} names an address that isn't https, which isn't used", declared.id)));
        }
        Ok(Self {
            id: declared.id.clone(),
            label: declared.label.clone(),
            issuer,
            keys: Mutex::new(Keys { set: metadata.jwks().clone(), refreshed: None }),
            metadata,
            client_id: ClientId::new(client_id),
            client_secret: ClientSecret::new(secret),
            redirect: RedirectUrl::new(redirect.to_owned())
                .map_err(|_| ServeError::new("the public address isn't one a provider can send people back to"))?,
            sign_ins: std::sync::atomic::AtomicU64::new(0),
            refused: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// The address to send a person to: the provider's authorization endpoint with this sign-in's state, nonce and PKCE challenge.
    pub fn authorize_url(&self, state: &str, nonce: &str, verifier: &str) -> Url {
        let client = CoreClient::from_provider_metadata(self.metadata.clone(), self.client_id.clone(), Some(self.client_secret.clone()))
            .set_redirect_uri(self.redirect.clone());
        let challenge = PkceCodeChallenge::from_code_verifier_sha256(&PkceCodeVerifier::new(verifier.to_owned()));
        let (state, nonce) = (state.to_owned(), nonce.to_owned());
        let (url, _, _) = client
            .authorize_url(AuthenticationFlow::<CoreResponseType>::AuthorizationCode, move || CsrfToken::new(state), move || Nonce::new(nonce))
            .add_scope(Scope::new("profile".to_owned()))
            .set_pkce_challenge(challenge)
            .url();
        url
    }

    /// Trades the code for tokens and verifies the ID token. Blocking: call it inside `spawn_blocking`.
    pub fn complete(&self, http: &Http, code: &str, verifier: &str, nonce: &str) -> Result<Identity, Fault> {
        let client = CoreClient::from_provider_metadata(self.metadata.clone(), self.client_id.clone(), Some(self.client_secret.clone()))
            .set_redirect_uri(self.redirect.clone());
        let tokens = client
            .exchange_code(AuthorizationCode::new(code.to_owned()))
            .map_err(|_| Fault::Rejected)?
            .set_pkce_verifier(PkceCodeVerifier::new(verifier.to_owned()))
            .request(http)
            .map_err(|e| match e {
                openidconnect::RequestTokenError::Request(_) => Fault::Unreachable,
                _ => Fault::Rejected,
            })?;
        let id_token = tokens.id_token().ok_or(Fault::NoIdToken)?;
        let nonce = Nonce::new(nonce.to_owned());
        let mut refreshed_here = false;
        loop {
            let keys = self.keys.lock().map(|k| k.set.clone()).map_err(|_| Fault::Invalid)?;
            let verifier = CoreIdTokenVerifier::new_public_client(self.client_id.clone(), self.metadata.issuer().clone(), keys)
                .set_allowed_algs([CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256, CoreJwsSigningAlgorithm::EcdsaP256Sha256]);
            match id_token.claims(&verifier, &nonce) {
                Ok(claims) => {
                    let sub = claims.subject().as_str();
                    if sub.is_empty() || sub.len() > MAX_SUB {
                        return Err(Fault::NoSubject);
                    }
                    let name = claims.name().and_then(|n| n.get(None)).map(|n| clean_name(n.as_str())).filter(|n| !n.is_empty());
                    return Ok(Identity { sub: sub.to_owned(), name });
                }
                // A key the set doesn't have may be a new one: fetch the set again, once, and at most once a minute.
                Err(ClaimsVerificationError::SignatureVerification(SignatureVerificationError::NoMatchingKey)) if !refreshed_here => {
                    refreshed_here = true;
                    if !self.refresh_keys(http) {
                        return Err(Fault::Invalid);
                    }
                }
                Err(_) => return Err(Fault::Invalid),
            }
        }
    }

    /// Fetches the key set again, if the last refresh was more than a minute ago. Whether the set was fetched.
    fn refresh_keys(&self, http: &Http) -> bool {
        {
            let Ok(mut keys) = self.keys.lock() else { return false };
            if keys.refreshed.is_some_and(|at| at.elapsed() < KEYS_REFRESH) {
                return false;
            }
            // Marked before the fetch, so a provider that is slow or down is asked once a minute, not once per sign-in.
            keys.refreshed = Some(Instant::now());
        }
        match CoreJsonWebKeySet::fetch(self.metadata.jwks_uri(), http) {
            Ok(set) => match self.keys.lock() {
                Ok(mut keys) => {
                    keys.set = set;
                    true
                }
                Err(_) => false,
            },
            Err(_) => false,
        }
    }
}

/// A display name: no control characters, trimmed, at most [`PERSON_NAME_CHARS`] characters.
fn clean_name(raw: &str) -> String {
    let kept: String = raw.chars().filter(|c| !c.is_control()).collect();
    kept.trim().chars().take(PERSON_NAME_CHARS as usize).collect()
}

/// Every provider of the site, found, with the HTTP client they share.
pub struct Oidc {
    pub providers: Vec<Arc<Provider>>,
    pub http: Arc<Http>,
}

impl Oidc {
    pub fn provider(&self, id: &str) -> Option<&Arc<Provider>> {
        self.providers.iter().find(|p| p.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_upper_case_with_underscores() {
        assert_eq!(client_id_variable("n3xu5"), "WEBCRAFT_AUTH_N3XU5_CLIENT_ID");
        assert_eq!(secret_variable("my-idp_2"), "WEBCRAFT_AUTH_MY_IDP_2_SECRET");
    }

    #[test]
    fn a_name_loses_control_characters_and_is_cut() {
        assert_eq!(clean_name("  Ada\u{0}\n Lovelace "), "Ada Lovelace");
        assert_eq!(clean_name(&"x".repeat(500)).chars().count(), PERSON_NAME_CHARS as usize);
    }

    #[test]
    fn an_origin_is_found_in_an_address() {
        assert_eq!(Http::origin_of("https://idp.test/a/b?c=d"), "https://idp.test");
        assert_eq!(Http::origin_of("https://idp.test:8443"), "https://idp.test:8443");
        let http = Http { agent: ureq::Agent::new_with_defaults(), rewrite: vec![("https://idp.test".into(), "http://127.0.0.1:9".into())] };
        assert_eq!(http.target("https://idp.test/jwks?x=1"), ("http://127.0.0.1:9/jwks?x=1".to_owned(), true));
        assert_eq!(http.target("https://other.test/jwks"), ("https://other.test/jwks".to_owned(), false));
        assert_eq!(http.target("http://127.0.0.1:9/jwks"), ("http://127.0.0.1:9/jwks".to_owned(), true));
    }
}
