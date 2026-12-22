//! Only dashboard reads. Never follow redirects or expose server error bodies or URLs.
use crate::telemetry::{Fault, Fleet, History, Pool, Rate, Snapshot, Stats};
use reqwest::{
    Client, Url,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    env,
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};
use tokio::task::JoinSet;

const LIMIT: usize = 16 * 1024 * 1024;

fn endpoint(input: &str) -> Result<Url, String> {
    let mut url = Url::parse(input).map_err(|_| "Invalid Radiance URL")?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Use a base URL without credentials, query or fragment".into());
    }
    let local = match url.host_str() {
        Some("localhost" | "[::1]") => true,
        Some(ip) => ip
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|v| v.is_loopback()),
        None => false,
    };
    if url.scheme() != "https" && !(local && url.scheme() == "http") {
        return Err("Use HTTPS outside loopback".into());
    }
    if !url.path().ends_with('/') {
        url.path_segments_mut()
            .map_err(|_| "Invalid base URL")?
            .push("");
    }
    Ok(url)
}

fn headers(path: Option<&Path>) -> Result<HeaderMap, String> {
    let key = if let Some(path) = path {
        let file = File::open(path).map_err(|_| "Cannot open key file")?;
        let meta = file.metadata().map_err(|_| "Cannot inspect key file")?;
        if !meta.is_file() {
            return Err("Key file must be a regular file".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err("Key file must be private (chmod 600)".into());
            }
        }
        let mut key = String::new();
        file.take(4097)
            .read_to_string(&mut key)
            .map_err(|_| "Cannot read key file")?;
        Some(key)
    } else {
        env::var_os("RADIANCE_API_KEY")
            .map(|v| v.into_string().map_err(|_| "Invalid key encoding"))
            .transpose()?
    };
    let mut map = HeaderMap::new();
    if let Some(raw) = key {
        let key = raw.trim_end_matches(['\r', '\n']);
        if raw.len() > 4096 || key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("Expected a single nonempty API key".into());
        }
        let mut value = HeaderValue::from_str(&format!("Bearer {key}"))
            .map_err(|_| "Invalid API key format")?;
        value.set_sensitive(true);
        map.insert(AUTHORIZATION, value);
    }
    Ok(map)
}

#[derive(Clone)]
pub struct Api {
    base: Url,
    http: Client,
}

#[derive(Deserialize)]
struct Catalog {
    data: Vec<Pool>,
}

impl Api {
    pub fn new(input: &str, key_file: Option<&Path>) -> Result<Self, String> {
        let base = endpoint(input)?;
        let http = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .default_headers(headers(key_file)?)
            .timeout(Duration::from_millis(1800))
            .build()
            .map_err(|_| "Cannot initialize HTTP client")?;
        Ok(Self { base, http })
    }
    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        model: Option<&str>,
        since: Rate,
    ) -> Result<T, Fault> {
        let mut url = self.base.join(path).map_err(|_| Fault::Invalid)?;
        if let Some(id) = model {
            url.query_pairs_mut().append_pair("model", id);
        }
        if let Some(t) = since {
            url.query_pairs_mut().append_pair("since", &t.to_string());
        }
        let classify = |e: reqwest::Error| {
            if e.is_timeout() {
                Fault::Timeout
            } else {
                Fault::Offline
            }
        };
        let mut response = self.http.get(url).send().await.map_err(classify)?;
        match response.status().as_u16() {
            200 => (),
            401 => return Err(Fault::Auth),
            403 => return Err(Fault::Forbidden),
            n => return Err(Fault::Http(n)),
        }
        if response.content_length().is_some_and(|n| n > LIMIT as u64) {
            return Err(Fault::Oversize);
        }
        let mut body = Vec::new();
        while let Some(bytes) = response.chunk().await.map_err(classify)? {
            if bytes.len() > LIMIT - body.len() {
                return Err(Fault::Oversize);
            }
            body.extend_from_slice(&bytes);
        }
        serde_json::from_slice(&body).map_err(|_| Fault::Invalid)
    }
    /// Fleet state gates model reads. Query only resident physical models, never pool aliases.
    pub async fn poll(&self, s: &mut Snapshot, manual: bool) {
        if !manual && s.fault.is_some_and(Fault::denied) {
            return;
        }
        let changed = match self
            .get::<History<Fleet>>("history", None, s.cursor)
            .await
            .and_then(|h| s.update(h, Instant::now()))
        {
            Ok(changed) => changed,
            Err(e) => {
                s.fault = Some(e);
                return;
            }
        };
        if manual || (changed || s.pool_fault.is_some()) && !s.pool_fault.is_some_and(Fault::denied)
        {
            match self.get::<Catalog>("v1/models", None, None).await {
                Ok(c) => {
                    s.pools = c
                        .data
                        .into_iter()
                        .filter(|p| p.pool.as_ref().is_some_and(|v| !v.is_empty()))
                        .take(128)
                        .collect();
                    s.pool_fault = None;
                }
                Err(e) => {
                    s.pool_fault = Some(e);
                    for p in &mut s.pools {
                        p.routes_to = None;
                    }
                }
            }
        }
        let Some(fleet) = s.fleet.as_mut() else {
            return;
        };
        for m in &mut fleet.models {
            m.virtual_id = s.pools.iter().any(|p| p.id == m.id);
        }
        let ids: Vec<_> = fleet
            .physical()
            .filter(|m| m.state == "resident")
            .map(|m| m.id.clone())
            .collect();
        s.details.retain(|id, _| ids.contains(id));
        let mut tasks = JoinSet::new();
        let mut pending = ids.into_iter();
        loop {
            while tasks.len() < 4 {
                let Some(id) = pending.next() else { break };
                let d = s.details.entry(id.clone()).or_default();
                if !manual && d.fault.is_some_and(Fault::denied) {
                    continue;
                }
                // Bound outage recovery to the visible minute and overlap the last
                // sample by 1 ms for completions reported at the cursor boundary.
                let since = d
                    .cursor()
                    .map(|t| (t - 0.001).max(0.))
                    .into_iter()
                    .chain(s.cursor.map(|v| (v - 60.0).max(0.0)))
                    .max_by(f64::total_cmp);
                let api = self.clone();
                tasks.spawn(async move {
                    let result = api.get::<History<Stats>>("history", Some(&id), since).await;
                    (id, result)
                });
            }
            match tasks.join_next().await {
                None => break,
                Some(Ok((id, result))) => {
                    let d = s.details.entry(id).or_default();
                    match result {
                        Ok(h) => d.update(h, Instant::now()),
                        Err(e) => d.fault = Some(e),
                    }
                }
                Some(Err(_)) => s.fault = Some(Fault::Invalid),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints() {
        for s in [
            "http://server:8000",
            "http://user:pass@localhost",
            "https://example.org?secret",
            "file:///tmp",
            "http://localhost.example.org",
            "https://example.org/#x",
        ] {
            assert!(endpoint(s).is_err());
        }
        for s in [
            "http://localhost:8000",
            "http://127.0.0.1",
            "http://[::1]",
            "https://example.org/base",
        ] {
            assert!(endpoint(s).is_ok());
        }
        assert_eq!(
            endpoint("https://example.org/base")
                .unwrap()
                .join("history")
                .unwrap()
                .path(),
            "/base/history"
        );
    }
}
