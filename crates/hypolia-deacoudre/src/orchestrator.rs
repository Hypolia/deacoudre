use std::time::Duration;

use hypolia_protocol::{
    HeartbeatRequest, JoinQueueRequest, JoinQueueResponse, MatchReport, MatchReportAck,
    PhaseUpdateRequest, SendToLobbyRequest, ServerPhase,
};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum OrchestratorClientError {
    #[error("orchestrateur injoignable : {0}")]
    Transport(#[from] reqwest::Error),
    #[error("réponse orchestrateur HTTP {0}")]
    HttpStatus(u16),
}

#[derive(Debug, Clone)]
pub struct OrchestratorClient {
    base_url: String,
    token: Option<String>,
    http: reqwest::Client,
}

impl OrchestratorClient {
    pub fn new(base_url: &str, token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            token,
            http,
        }
    }

    fn apply_auth(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    async fn check(
        response: reqwest::Response,
    ) -> Result<reqwest::Response, OrchestratorClientError> {
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(OrchestratorClientError::HttpStatus(
                response.status().as_u16(),
            ))
        }
    }

    pub async fn send_heartbeat(
        &self,
        request: &HeartbeatRequest,
    ) -> Result<(), OrchestratorClientError> {
        let response = self
            .apply_auth(
                self.http
                    .post(format!("{}/api/v1/servers/heartbeat", self.base_url)),
            )
            .json(request)
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    pub async fn update_phase(
        &self,
        server_id: &str,
        phase: ServerPhase,
    ) -> Result<(), OrchestratorClientError> {
        let response = self
            .apply_auth(self.http.post(format!(
                "{}/api/v1/servers/{server_id}/phase",
                self.base_url
            )))
            .json(&PhaseUpdateRequest { phase })
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    pub async fn join_queue(
        &self,
        request: &JoinQueueRequest,
    ) -> Result<JoinQueueResponse, OrchestratorClientError> {
        let response = self
            .apply_auth(
                self.http
                    .post(format!("{}/api/v1/queue/join", self.base_url)),
            )
            .json(request)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }

    pub async fn send_player_to_lobby(
        &self,
        player_uuid: Uuid,
        reason: Option<String>,
    ) -> Result<(), OrchestratorClientError> {
        let response = self
            .apply_auth(self.http.post(format!(
                "{}/api/v1/players/{player_uuid}/send-lobby",
                self.base_url
            )))
            .json(&SendToLobbyRequest { reason })
            .send()
            .await?;
        Self::check(response).await.map(|_| ())
    }

    pub async fn post_match_report(
        &self,
        report: &MatchReport,
    ) -> Result<MatchReportAck, OrchestratorClientError> {
        let response = self
            .apply_auth(self.http.post(format!("{}/api/v1/matches", self.base_url)))
            .json(report)
            .send()
            .await?;
        Ok(Self::check(response).await?.json().await?)
    }
}
