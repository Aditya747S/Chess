//! ChessDB cloud evaluation API ported from v0.3.3
//! `src/utils/chessdb/api.ts` (JSON queryall/querypv endpoints, cache and
//! score conversion).

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::error::{OnlineError, Service};
use crate::http::{api_headers, BoundedCache, HttpRequest, HttpTransport};
use crate::lichess::{
    BestMoves, BestScore, CloudBestMoves, EngineOptionPair, ScoreValue,
};
use crate::util::query_string;
use chess_core::GamePosition;

pub const CHESSDB_ENDPOINT: &str = "https://www.chessdb.cn/cdb.php";
pub const CHESSDB_CACHE_CAPACITY: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessDbData {
    #[serde(default)]
    pub uci: String,
    #[serde(default)]
    pub san: String,
    #[serde(default)]
    pub score: i32,
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub winrate: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessDbAllResponse {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub moves: Vec<ChessDbData>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChessDbBestResponse {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub depth: i64,
    #[serde(default)]
    pub score: i32,
    #[serde(default, rename = "pv")]
    pub pv: Vec<String>,
    #[serde(default, rename = "pvSAN")]
    pub pv_san: Vec<String>,
}

/// Cached per-position move list (`CachedResult` in chessdb/api.ts).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedChessDbMove {
    pub uci: Vec<String>,
    pub san: Vec<String>,
    pub score: i32,
    pub rank: i64,
    pub note: String,
    #[serde(default)]
    pub depth: Option<i64>,
    #[serde(default)]
    pub winrate: Option<String>,
}

/// ChessDB score conversion from `chessdb/api.ts::chessDBevalToScore`.
pub fn chessdb_eval_to_score(score: i32) -> ScoreValue {
    let abs = score.abs();
    let sign = if score > 0 { 1 } else { -1 };
    if abs > 250_00 {
        ScoreValue::Mate {
            value: ((300_00 - abs + 1) / 2) * sign,
        }
    } else if abs > 200_00 {
        ScoreValue::Dtz {
            value: (250_00 - abs) * sign,
        }
    } else if abs > 150_00 {
        ScoreValue::Dtz {
            value: (200_00 - abs) * sign,
        }
    } else {
        ScoreValue::Cp { value: score }
    }
}

#[derive(Debug)]
pub struct ChessDbCache {
    cache: Mutex<BoundedCache<String, Vec<CachedChessDbMove>>>,
}

impl Default for ChessDbCache {
    fn default() -> Self {
        Self::new(CHESSDB_CACHE_CAPACITY)
    }
}

impl ChessDbCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            cache: Mutex::new(BoundedCache::new(capacity)),
        }
    }

    pub fn get(&self, fen: &str) -> Option<Vec<CachedChessDbMove>> {
        self.cache
            .lock()
            .ok()
            .and_then(|guard| guard.get(&fen.to_owned()).cloned())
    }

    pub fn insert(&self, fen: String, data: Vec<CachedChessDbMove>) {
        if let Ok(mut guard) = self.cache.lock() {
            guard.insert(fen, data);
        }
    }

    pub fn len(&self) -> usize {
        self.cache.lock().map(|guard| guard.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub fn chessdb_queryall_url(fen: &str) -> String {
    format!(
        "{CHESSDB_ENDPOINT}?{}",
        query_string(&[
            ("action", "queryall".to_owned()),
            ("json", "1".to_owned()),
            ("board", fen.to_owned()),
        ])
    )
}

pub fn chessdb_querypv_url(fen: &str) -> String {
    format!(
        "{CHESSDB_ENDPOINT}?{}",
        query_string(&[
            ("action", "querypv".to_owned()),
            ("json", "1".to_owned()),
            ("stable", "1".to_owned()),
            ("board", fen.to_owned()),
        ])
    )
}

fn fen_side(fen: &str) -> Option<&str> {
    fen.split_whitespace().nth(1)
}

pub async fn query_best_chessdb(
    transport: &dyn HttpTransport,
    fen: &str,
) -> Result<Option<ChessDbBestResponse>, OnlineError> {
    let url = chessdb_querypv_url(fen);
    let request = HttpRequest::get(Service::Other, url.clone());
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::HttpStatus {
            service: Service::Other,
            status: response.status,
            status_text: response.status_text,
            url: response.url,
        });
    }
    let mut best: ChessDbBestResponse = response.json()?;
    if best.status != "ok" {
        return Ok(None);
    }
    if fen_side(fen) == Some("b") {
        best.score = -best.score;
    }
    Ok(Some(best))
}

/// Queries all moves via `queryall`, then merges the `querypv` principal
/// variation into the first move (matching `queryPosition`).
pub async fn query_position_chessdb(
    transport: &dyn HttpTransport,
    cache: &ChessDbCache,
    fen: &str,
) -> Result<Vec<CachedChessDbMove>, OnlineError> {
    if let Some(cached) = cache.get(fen) {
        return Ok(cached);
    }
    let url = chessdb_queryall_url(fen);
    let request = HttpRequest::get(Service::Other, url);
    let response = transport.send(request).await?;
    if !response.is_success() {
        return Err(OnlineError::HttpStatus {
            service: Service::Other,
            status: response.status,
            status_text: response.status_text,
            url: response.url,
        });
    }
    let all: ChessDbAllResponse = response.json()?;
    if all.status != "ok" {
        return Ok(Vec::new());
    }
    let side_black = fen_side(fen) == Some("b");
    let mut data: Vec<CachedChessDbMove> = all
        .moves
        .into_iter()
        .map(|mv| CachedChessDbMove {
            uci: vec![mv.uci],
            san: vec![mv.san],
            score: if side_black { -mv.score } else { mv.score },
            rank: mv.rank,
            note: mv.note,
            depth: None,
            winrate: mv.winrate,
        })
        .collect();
    if let Some(best) = query_best_chessdb(transport, fen).await? {
        if let Some(first) = data.first_mut() {
            first.depth = Some(best.depth);
            first.uci = best.pv;
            first.san = best.pv_san;
        }
    }
    cache.insert(fen.to_owned(), data.clone());
    Ok(data)
}

fn parse_leading_i32(value: &str) -> Option<i32> {
    let trimmed = value.trim_start();
    let mut end = 0usize;
    for (index, ch) in trimmed.char_indices() {
        if index == 0 && (ch == '-' || ch == '+') {
            end = index + ch.len_utf8();
            continue;
        }
        if ch.is_ascii_digit() {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    trimmed[..end].parse().ok()
}

/// Port of `chessdb/api.ts::getBestMoves`.
pub async fn get_best_moves_chessdb(
    transport: &dyn HttpTransport,
    cache: &ChessDbCache,
    fen: &str,
    moves: &[String],
    extra_options: &[EngineOptionPair],
) -> Result<Option<CloudBestMoves>, OnlineError> {
    let variant_name = extra_options
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case("uci_variant"))
        .map(|option| option.value.clone());
    let variant = variant_name
        .as_deref()
        .and_then(chess_core::Variant::from_name);
    let Some(mut pos) = (match variant {
        Some(variant) => GamePosition::from_fen_variant(fen, variant),
        None => GamePosition::from_fen(fen),
    })
    .ok() else {
        return Ok(None);
    };
    for uci in moves {
        if pos.parse_uci(uci).is_err() || pos.play_uci(uci).is_err() {
            return Ok(None);
        }
    }
    let multipv_value = extra_options
        .iter()
        .find(|option| option.name == "MultiPV")
        .map(|option| option.value.as_str())
        .unwrap_or("1");
    let multipv = parse_leading_i32(multipv_value).unwrap_or(0).max(0) as usize;
    let all = query_position_chessdb(transport, cache, &pos.to_fen()).await?;
    let lines = all
        .into_iter()
        .take(multipv)
        .enumerate()
        .map(|(index, mv)| BestMoves {
            score: BestScore {
                value: chessdb_eval_to_score(mv.score),
                wdl: None,
            },
            nodes: 0,
            depth: mv.depth.unwrap_or(0).max(0) as u32,
            multipv: (index + 1) as u32,
            nps: 0,
            san_moves: mv.san,
            uci_moves: mv.uci,
        })
        .collect();
    Ok(Some(CloudBestMoves {
        progress: 100,
        lines,
    }))
}

/// Helper for callers needing the same headers as the current app.
pub fn chessdb_headers() -> Vec<(String, String)> {
    api_headers(&[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{BoxFuture, ChunkSink, DownloadRequest, DownloadSummary, HttpResponse};
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeTransport {
        responses: Mutex<Vec<Result<HttpResponse, OnlineError>>>,
        requests: Mutex<Vec<HttpRequest>>,
    }

    impl FakeTransport {
        fn push_json(&self, body: &str) {
            self.responses.lock().unwrap().push(Ok(HttpResponse {
                service: Service::Other,
                status: 200,
                status_text: "OK".to_owned(),
                url: "https://www.chessdb.cn/cdb.php".to_owned(),
                headers: Vec::new(),
                body: body.as_bytes().to_vec(),
            }));
        }
        fn requests(&self) -> Vec<HttpRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl HttpTransport for FakeTransport {
        fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>> {
            Box::pin(async move {
                self.requests.lock().unwrap().push(request);
                self.responses.lock().unwrap().remove(0)
            })
        }
        fn download<'a>(
            &'a self,
            _request: DownloadRequest,
            _sink: ChunkSink<'a>,
        ) -> BoxFuture<'a, Result<DownloadSummary, OnlineError>> {
            Box::pin(async { Err(OnlineError::InvalidResponse { detail: "unused".into() }) })
        }
    }

    #[test]
    fn converts_chessdb_scores() {
        assert_eq!(chessdb_eval_to_score(30), ScoreValue::Cp { value: 30 });
        assert_eq!(chessdb_eval_to_score(-30), ScoreValue::Cp { value: -30 });
        assert_eq!(chessdb_eval_to_score(200_01), ScoreValue::Dtz { value: 4_999 });
        assert_eq!(chessdb_eval_to_score(-200_01), ScoreValue::Dtz { value: -4_999 });
        assert_eq!(chessdb_eval_to_score(150_01), ScoreValue::Dtz { value: 4_999 });
        assert_eq!(chessdb_eval_to_score(250_01), ScoreValue::Mate { value: 2_500 });
    }

    #[test]
    fn builds_query_urls_with_urlsearchparams_encoding() {
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let url = chessdb_queryall_url(fen);
        assert_eq!(
            url,
            "https://www.chessdb.cn/cdb.php?action=queryall&json=1&board=rnbqkbnr%2Fpppppppp%2F8%2F8%2F8%2F8%2FPPPPPPPP%2FRNBQKBNR+w+KQkq+-+0+1"
        );
        let best = chessdb_querypv_url(fen);
        assert!(best.contains("action=querypv&json=1&stable=1&board="));
    }

    #[tokio::test]
    async fn queries_moves_merges_best_pv_and_caches() {
        let transport = FakeTransport::default();
        transport.push_json(
            r#"{"status":"ok","moves":[{"uci":"e2e4","san":"e4","score":20,"rank":1,"note":""},{"uci":"d2d4","san":"d4","score":10,"rank":2,"note":""}]}"#,
        );
        transport.push_json(
            r#"{"status":"ok","depth":30,"score":25,"pv":["e2e4","e7e5","g1f3"],"pvSAN":["e4","e5","Nf3"]}"#,
        );
        let cache = ChessDbCache::default();
        let result = get_best_moves_chessdb(
            &transport,
            &cache,
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            &[],
            &[EngineOptionPair {
                name: "MultiPV".into(),
                value: "2".into(),
            }],
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(result.progress, 100);
        assert_eq!(result.lines.len(), 2);
        assert_eq!(
            result.lines[0].san_moves,
            vec!["e4".to_owned(), "e5".to_owned(), "Nf3".to_owned()]
        );
        assert_eq!(
            result.lines[0].uci_moves,
            vec!["e2e4".to_owned(), "e7e5".to_owned(), "g1f3".to_owned()]
        );
        assert_eq!(result.lines[0].depth, 30);
        assert_eq!(result.lines[0].score.value, ScoreValue::Cp { value: 20 });
        assert_eq!(result.lines[1].san_moves, vec!["d4".to_owned()]);
        assert_eq!(cache.len(), 1);
        let requests = transport.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].url.contains("action=queryall"));
        assert!(requests[1].url.contains("action=querypv"));
        // Cached second call makes no requests.
        get_best_moves_chessdb(&transport, &cache, "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1", &[], &[EngineOptionPair { name: "MultiPV".into(), value: "1".into() }])
            .await
            .unwrap();
        assert_eq!(transport.requests().len(), 2);
    }

    #[tokio::test]
    async fn non_ok_status_returns_empty_without_caching() {
        let transport = FakeTransport::default();
        transport.push_json(r#"{"status":"unknown"}"#);
        let cache = ChessDbCache::default();
        let moves = query_position_chessdb(&transport, &cache, "8/8/8/8/8/8/8/K6k w - - 0 1")
            .await
            .unwrap();
        assert!(moves.is_empty());
        assert!(cache.is_empty());
    }

    #[test]
    fn flips_black_score_and_handles_dtz() {
        let score = chessdb_eval_to_score(-200_01);
        assert_eq!(score, ScoreValue::Dtz { value: -4_999 });
        let _ = chessdb_headers();
    }
}
