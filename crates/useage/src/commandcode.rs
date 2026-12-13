use serde::{Deserialize, Serialize};
use std::time::Duration;

// Undocumented endpoint used by the official CLI's `/usage` command.
const CREDITS_URL: &str = "https://api.commandcode.ai/v1/billing/credits";

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCodeUsage {
    pub credits: Credits,
    pub window_limits: WindowLimits,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Credits {
    pub monthly_credits: f64,
    pub purchased_credits: f64,
    pub free_credits: f64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLimits {
    pub limited: bool,
    pub five_hour: Option<UsageWindow>,
    pub weekly: Option<UsageWindow>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub used: f64,
    pub cap: f64,
    #[serde(default)]
    pub exceeded: bool,
    /// Unix milliseconds.
    pub reset_at: i64,
}

pub async fn read() -> Result<CommandCodeUsage, String> {
    let api_key = crate::auth::api_key("commandcode").await?;
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(concat!(
            "Vesper/",
            env!("CARGO_PKG_VERSION"),
            " command code usage"
        ))
        .build()
        .map_err(|error| format!("Could not create Command Code client: {error}"))?
        .get(CREDITS_URL)
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(|error| format!("Could not query Command Code usage: {error}"))?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err("Command Code rejected the pi commandcode API key".to_owned());
    }
    if !status.is_success() {
        return Err(format!("Command Code usage request failed: HTTP {status}"));
    }
    let body = response
        .text()
        .await
        .map_err(|error| format!("Could not read Command Code response: {error}"))?;
    serde_json::from_str(&body)
        .map_err(|error| format!("Command Code returned an unsupported usage payload: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_credits_and_windows() {
        let usage: CommandCodeUsage = serde_json::from_value(serde_json::json!({
            "credits": {
                "belowThreshold": false,
                "creditThreshold": 0,
                "monthlyCredits": 66.97,
                "purchasedCredits": 0,
                "freeCredits": 1.5
            },
            "windowLimits": {
                "limited": true,
                "exceeded": null,
                "fiveHour": { "used": 3.03, "cap": 14, "exceeded": false, "resetAt": 1797133486370_i64 },
                "weekly": { "used": 35, "cap": 35, "exceeded": true, "resetAt": 1797720286370_i64 }
            },
            "sandboxAccess": true
        }))
        .expect("valid usage response");

        assert_eq!(usage.credits.free_credits, 1.5);
        let weekly = usage.window_limits.weekly.expect("weekly window");
        assert!(weekly.exceeded);
        assert_eq!(weekly.reset_at, 1_797_720_286_370);
    }

    #[test]
    fn accepts_unlimited_accounts() {
        let usage: CommandCodeUsage = serde_json::from_value(serde_json::json!({
            "credits": { "monthlyCredits": 0, "purchasedCredits": 12, "freeCredits": 0 },
            "windowLimits": { "limited": false, "fiveHour": null, "weekly": null }
        }))
        .expect("valid unlimited response");

        assert!(!usage.window_limits.limited);
        assert!(usage.window_limits.five_hour.is_none());
    }

    #[tokio::test]
    #[ignore = "requires a pi commandcode API key"]
    async fn reads_live_usage() {
        read().await.expect("Command Code usage should be readable");
    }
}
