use crate::{Context, Result, string};
use serde_json::{Value, json};
impl Context {
    pub(crate) fn address(&self, service: &str, path: &str) -> Result<String> {
        let base = match service {
            "beszel" => return Err("invalid"),
            "weather" => {
                return Ok(self
                    .env("METEO_URL")?
                    .replace("forecast_days=2", "forecast_days=3"));
            }
            "dsm" | "freebox" => {
                let name = service.to_uppercase();
                format!(
                    "https://{}:{}",
                    self.env(&format!("{name}_HOST_API"))?,
                    self.env(&format!("{name}_PORT_API"))?
                        .parse::<u16>()
                        .map_err(|_| "invalid")?
                )
            }
            "airvpn" => "https://airvpn.org".to_string(),
            _ => self.env(&format!("NEXT_{}_URL", service.to_uppercase()))?,
        };
        Ok(format!("{}{path}", base.trim_end_matches('/')))
    }
    pub fn api(&self, service: &str, path: &str) -> Result<Value> {
        serde_json::from_slice(&self.bytes(service, path)?).map_err(|_| "invalid")
    }
    pub fn post(&self, service: &str, path: &str, body: Value) -> Result<Value> {
        let token = match service {
            "bookorbit" => Some(self.env("BOOKORBIT_API")?),
            "airvpn" => None,
            "beszel" if self.simulated() => None,
            _ => return Err("invalid"),
        };
        let headers: Vec<_> = token
            .as_deref()
            .map(|t| ("X-Api-Key", t))
            .into_iter()
            .collect();
        let bytes = self.request(
            &self.agent,
            service,
            path,
            &headers,
            Some(("application/json", &body.to_string())),
        )?;
        serde_json::from_slice(&bytes).map_err(|_| "invalid")
    }
    pub fn bytes(&self, service: &str, path: &str) -> Result<Vec<u8>> {
        let (header, key) = match service {
            "seedbox" => (
                "Authorization",
                format!("Bearer {}", self.env("SEEDBOX_API")?),
            ),
            "plex" => ("X-Plex-Token", self.env("PLEX_API")?),
            // Les scénarios de démonstration conservent leurs réponses locales.
            "beszel" if self.simulated() => {
                let token = match self.cache_get("beszel_token") {
                    Some(v) => v,
                    None => {
                        let login = self.post(
                            "beszel",
                            "/api/collections/users/auth-with-password",
                            json!({}),
                        )?;
                        let token = json!(string(&login["token"])?);
                        self.cache_put("beszel_token", token.clone(), 3600);
                        token
                    }
                };
                ("Authorization", format!("Bearer {}", string(&token)?))
            }
            "tautulli" | "radarr" | "sonarr" | "bookorbit" | "seerr" | "gluetun" => (
                "X-Api-Key",
                self.env(&format!("{}_API", service.to_uppercase()))?,
            ),
            "docker" | "dockhand" | "weather" | "myelectricaldata" => {
                return self.request(&self.agent, service, path, &[], None);
            }
            _ => return Err("invalid"),
        };
        match self.request(&self.agent, service, path, &[(header, &key)], None) {
            Err("auth") if service == "beszel" => {
                self.cache_put("beszel_token", Value::Null, 0);
                Err("auth")
            }
            other => other,
        }
    }
}

#[test]
fn no_network_and_no_redirects() {
    let ctx = Context::offline();
    assert_eq!(ctx.api("plex", "/status/sessions"), Err("unavailable"));
    for path in [
        "//outside",
        "https://example.invalid",
        "/../other",
        "/x\nmore",
    ] {
        assert_eq!(ctx.bytes("plex", path), Err("invalid"));
    }
}
