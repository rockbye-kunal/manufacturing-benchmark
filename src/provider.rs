use super::*;
use reqwest::blocking::Client;
#[derive(clap::Args)]
pub struct Config {
    #[arg(long,value_parser=["reference","null","openai","anthropic"])]
    pub provider: String,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub revision: Option<String>,
    #[arg(long)]
    pub base_url: Option<String>,
    #[arg(long)]
    pub api_key_env: Option<String>,
    #[arg(long)]
    pub temperature: Option<f64>,
    #[arg(long)]
    pub max_tokens: Option<u32>,
}
pub struct Api<'a> {
    cfg: &'a Config,
    url: String,
    key: Option<String>,
    client: Client,
}
impl<'a> Api<'a> {
    pub fn live(&self) -> bool {
        matches!(self.cfg.provider.as_str(), "anthropic" | "openai")
    }
    pub fn new(c: &'a Config) -> Result<Self> {
        let ant = c.provider == "anthropic";
        let live = ant || c.provider == "openai";
        ensure!(
            !live || c.model.as_deref().is_some_and(|s| !s.is_empty()),
            "specify --model"
        );
        ensure!(
            c.max_tokens != Some(0) && c.temperature.is_none_or(|x| x.is_finite() && x >= 0.),
            "invalid generation settings"
        );
        let base = c.base_url.as_deref().unwrap_or(if ant {
            "https://api.anthropic.com/v1"
        } else {
            "https://api.openai.com/v1"
        });
        let key_env = c.api_key_env.as_deref().or_else(|| {
            (live && c.base_url.is_none()).then_some(if ant {
                "ANTHROPIC_API_KEY"
            } else {
                "OPENAI_API_KEY"
            })
        });
        let key = key_env
            .map(|e| std::env::var(e).with_context(|| format!("missing {e}")))
            .transpose()?;
        let u = reqwest::Url::parse(base)?;
        ensure!(
            u.scheme() == "https"
                || u.scheme() == "http"
                    && (key.is_none()
                        || matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))),
            "use HTTPS with credentials"
        );
        let url = format!(
            "{}/{}",
            base.trim_end_matches('/'),
            if ant { "messages" } else { "chat/completions" }
        );
        Ok(Self {
            cfg: c,
            url,
            key,
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(600))
                .build()?,
        })
    }
    pub fn chat(&mut self, t: &V, step: usize, msg: &[V]) -> Result<String> {
        let c = self.cfg;
        match c.provider.as_str() {
            "reference" => return Ok(reference(t, step)),
            "null" => return Ok(String::new()),
            _ => (),
        }
        let ant = c.provider == "anthropic";
        let mut body = json!({"model":c.model});
        if ant {
            body["system"] = msg[0]["content"].clone();
            body["messages"] = json!(&msg[1..]);
            body["max_tokens"] = json!(c.max_tokens.unwrap_or(8192))
        } else {
            body["messages"] = json!(msg);
            if let Some(n) = c.max_tokens {
                body[if c.base_url.is_none() {
                    "max_completion_tokens"
                } else {
                    "max_tokens"
                }] = json!(n)
            }
        }
        if let Some(temp) = c.temperature {
            body["temperature"] = json!(temp)
        }
        for attempt in 0..4 {
            let mut req = self.client.post(&self.url).json(&body);
            if ant {
                req = req.header("anthropic-version", "2023-06-01")
            }
            if let Some(k) = &self.key {
                req = if ant {
                    req.header("x-api-key", k)
                } else {
                    req.bearer_auth(k)
                }
            }
            let res = req.send().map_err(reqwest::Error::without_url)?;
            if matches!(res.status().as_u16(), 429 | 500 | 502 | 503 | 504 | 529) && attempt < 3 {
                std::thread::sleep(std::time::Duration::from_secs(2 << attempt));
                continue;
            }
            ensure!(res.status().is_success(), "provider HTTP {}", res.status());
            let v: V = res.json().map_err(reqwest::Error::without_url)?;
            if ant {
                return Ok(v["content"]
                    .as_array()
                    .context("missing content")?
                    .iter()
                    .filter_map(|b| b["text"].as_str())
                    .collect());
            }
            return Ok(v["choices"][0]["message"]["content"]
                .as_str()
                .context("missing chat content")?
                .to_owned());
        }
        bail!("provider retries exhausted")
    }
}
