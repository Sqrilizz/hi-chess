use crate::{
    personality::{Moment, line},
    review::{GameReview, review_game},
    search::{halfmove_clock_after, insufficient_material},
    uci_client::UciEngine,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chess::{Board, BoardStatus, ChessMove, Color};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    str::FromStr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const DEFAULT_MODEL: &str = "models/hi-v3-mixed.bpk";

#[derive(RustEmbed)]
#[folder = "app/dist/"]
struct AppAssets;

#[derive(Clone, Debug, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub default: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewGameRequest {
    pub level: u8,
    pub model: String,
    pub player: String,
    pub base_ms: u64,
    pub increment_ms: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MoveRequest {
    pub uci: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReviewRequest {
    pub depth: u16,
}

#[derive(Clone, Debug, Serialize)]
pub struct PublicState {
    pub game_id: u64,
    pub initial_fen: String,
    pub fen: String,
    pub moves: Vec<String>,
    pub player: String,
    pub level: u8,
    pub model: String,
    pub white_ms: u64,
    pub black_ms: u64,
    pub increment_ms: u64,
    pub thinking: bool,
    pub result: Option<String>,
    pub result_reason: Option<String>,
    pub message: String,
    pub avatar_moment: String,
    pub turn: String,
}

#[derive(Clone, Debug)]
struct GameState {
    game_id: u64,
    initial_fen: String,
    board: Board,
    hashes: Vec<u64>,
    moves: Vec<ChessMove>,
    halfmove_clock: u16,
    player: Color,
    level: u8,
    model: String,
    white_ms: u64,
    black_ms: u64,
    increment_ms: u64,
    last_tick: Option<Instant>,
    thinking: bool,
    result: Option<String>,
    result_reason: Option<String>,
    message: String,
    avatar_moment: String,
}

impl GameState {
    fn new(request: NewGameRequest, game_id: u64) -> Result<Self, String> {
        if !(1..=5).contains(&request.level) {
            return Err("level must be between 1 and 5".to_string());
        }
        if request.base_ms == 0 {
            return Err("base time must be positive".to_string());
        }
        let player = match request.player.as_str() {
            "white" => Color::White,
            "black" => Color::Black,
            "random" => {
                if rand::random() {
                    Color::White
                } else {
                    Color::Black
                }
            }
            _ => return Err("player must be white, black or random".to_string()),
        };
        let board = Board::from_str(START_FEN).map_err(|error| error.to_string())?;
        Ok(Self {
            game_id,
            initial_fen: START_FEN.to_string(),
            board,
            hashes: vec![board.get_hash()],
            moves: Vec::new(),
            halfmove_clock: 0,
            player,
            level: request.level,
            model: request.model,
            white_ms: request.base_ms,
            black_ms: request.base_ms,
            increment_ms: request.increment_ms,
            last_tick: Some(Instant::now()),
            thinking: false,
            result: None,
            result_reason: None,
            message: line(Moment::GameStart, game_id as usize).to_string(),
            avatar_moment: "game-start".to_string(),
        })
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(previous) = self.last_tick
            && self.result.is_none()
        {
            let elapsed = now.duration_since(previous).as_millis() as u64;
            if self.board.side_to_move() == Color::White {
                self.white_ms = self.white_ms.saturating_sub(elapsed);
            } else {
                self.black_ms = self.black_ms.saturating_sub(elapsed);
            }
            if self.white_ms == 0 || self.black_ms == 0 {
                self.finish_timeout();
                return;
            }
        }
        self.last_tick = Some(now);
    }

    fn finish_timeout(&mut self) {
        self.result = Some(if self.white_ms == 0 {
            "0-1".to_string()
        } else {
            "1-0".to_string()
        });
        self.result_reason = Some("time out".to_string());
        self.thinking = false;
        self.last_tick = None;
        self.message = line(Moment::Defeat, self.moves.len()).to_string();
        self.avatar_moment = "defeat".to_string();
    }

    fn apply_move(&mut self, chess_move: ChessMove) -> Result<(), String> {
        if !self.board.legal(chess_move) {
            return Err("illegal move".to_string());
        }
        if self.board.side_to_move() == Color::White {
            self.white_ms = self.white_ms.saturating_add(self.increment_ms);
        } else {
            self.black_ms = self.black_ms.saturating_add(self.increment_ms);
        }
        self.halfmove_clock = halfmove_clock_after(&self.board, self.halfmove_clock, chess_move);
        self.board = self.board.make_move_new(chess_move);
        self.moves.push(chess_move);
        self.hashes.push(self.board.get_hash());
        self.check_result();
        Ok(())
    }

    fn check_result(&mut self) {
        let result = match self.board.status() {
            BoardStatus::Checkmate => Some((
                if self.board.side_to_move() == Color::White {
                    "0-1".to_string()
                } else {
                    "1-0".to_string()
                },
                "checkmate".to_string(),
            )),
            BoardStatus::Stalemate => Some(("1/2-1/2".to_string(), "stalemate".to_string())),
            BoardStatus::Ongoing
                if self.halfmove_clock >= 100 || insufficient_material(&self.board) =>
            {
                Some(("1/2-1/2".to_string(), "draw".to_string()))
            }
            BoardStatus::Ongoing
                if self
                    .hashes
                    .iter()
                    .filter(|hash| **hash == self.board.get_hash())
                    .count()
                    >= 3 =>
            {
                Some(("1/2-1/2".to_string(), "repetition".to_string()))
            }
            BoardStatus::Ongoing => None,
        };
        if let Some((result, reason)) = result {
            self.result = Some(result);
            self.result_reason = Some(reason);
            self.thinking = false;
            self.last_tick = None;
            let player_won = (self.player == Color::White && self.result.as_deref() == Some("1-0"))
                || (self.player == Color::Black && self.result.as_deref() == Some("0-1"));
            let moment = if self.result.as_deref() == Some("1/2-1/2") {
                Moment::Draw
            } else if player_won {
                Moment::Victory
            } else {
                Moment::Defeat
            };
            self.message = line(moment, self.moves.len() / 2).to_string();
            self.avatar_moment = match moment {
                Moment::Draw => "draw",
                Moment::Victory => "victory",
                Moment::Defeat => "defeat",
                _ => "good",
            }
            .to_string();
        }
    }

    fn public(&mut self) -> PublicState {
        self.tick();
        PublicState {
            game_id: self.game_id,
            initial_fen: self.initial_fen.clone(),
            fen: self.board.to_string(),
            moves: self
                .moves
                .iter()
                .map(|chess_move| chess_move.to_string())
                .collect(),
            player: color_name(self.player).to_string(),
            level: self.level,
            model: self.model.clone(),
            white_ms: self.white_ms,
            black_ms: self.black_ms,
            increment_ms: self.increment_ms,
            thinking: self.thinking,
            result: self.result.clone(),
            result_reason: self.result_reason.clone(),
            message: self.message.clone(),
            avatar_moment: self.avatar_moment.clone(),
            turn: color_name(self.board.side_to_move()).to_string(),
        }
    }
}

#[derive(Clone)]
pub struct AppStore {
    state: Arc<Mutex<GameState>>,
    engine: Arc<Mutex<Option<UciEngine>>>,
    models: Arc<Vec<ModelInfo>>,
}

impl AppStore {
    fn new() -> Result<Self, String> {
        let state = GameState::new(
            NewGameRequest {
                level: 3,
                model: DEFAULT_MODEL.to_string(),
                player: "white".to_string(),
                base_ms: 300_000,
                increment_ms: 50,
            },
            0,
        )?;
        Ok(Self {
            state: Arc::new(Mutex::new(state)),
            engine: Arc::new(Mutex::new(None)),
            models: Arc::new(list_models()?),
        })
    }
}

pub async fn run(port: u16, open_browser: bool) -> Result<(), String> {
    let store = AppStore::new()?;
    let app = Router::new()
        .route("/", get(index))
        .route("/assets/{*path}", get(bundled_asset))
        .route("/{*path}", get(asset))
        .route("/api/models", get(models))
        .route("/api/state", get(state))
        .route("/api/new", post(new_game))
        .route("/api/move", post(make_move))
        .route("/api/takeback", post(takeback))
        .route("/api/resign", post(resign))
        .route("/api/review", post(review))
        .route("/api/say", get(say))
        .with_state(store);

    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| format!("failed to bind port {port}: {error}"))?;
    let url = format!("http://127.0.0.1:{port}");
    println!("HI app: {url}");
    if open_browser {
        open_url(&url);
    }
    axum::serve(listener, app)
        .await
        .map_err(|error| format!("app server failed: {error}"))
}

async fn index() -> Response {
    serve_asset("index.html")
}

async fn bundled_asset(Path(path): Path<String>) -> Response {
    serve_asset(&format!("assets/{path}"))
}

async fn asset(Path(path): Path<String>) -> Response {
    serve_asset(&path)
}

fn serve_asset(path: &str) -> Response {
    let Some(file) = AppAssets::get(path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let content_type = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache".to_string()),
        ],
        file.data,
    )
        .into_response()
}

async fn models(State(store): State<AppStore>) -> Json<Vec<ModelInfo>> {
    Json(store.models.as_ref().clone())
}

async fn state(State(store): State<AppStore>) -> Json<PublicState> {
    let mut state = lock_state(&store);
    Json(state.public())
}

async fn new_game(
    State(store): State<AppStore>,
    Json(request): Json<NewGameRequest>,
) -> Result<Json<PublicState>, (StatusCode, String)> {
    let model = request.model.clone();
    if !model_exists(&model) {
        return Err((StatusCode::BAD_REQUEST, "model file not found".to_string()));
    }
    let mut engine_guard = store.engine.lock().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "engine lock failed".to_string(),
        )
    })?;
    if let Some(mut engine) = engine_guard.take() {
        engine.close();
    }
    let executable = std::env::current_exe()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let mut engine = UciEngine::spawn(executable, &[], "HI")
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let opponent_elo = [800, 1_100, 1_400, 1_700, 2_100][(request.level.clamp(1, 5) - 1) as usize];
    engine
        .handshake(&[
            ("UseModel".to_string(), "true".to_string()),
            ("ModelPath".to_string(), model),
            ("Level".to_string(), request.level.to_string()),
            ("OpponentElo".to_string(), opponent_elo.to_string()),
        ])
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    *engine_guard = Some(engine);
    drop(engine_guard);

    let mut state = lock_state(&store);
    let game_id = state.game_id.wrapping_add(1);
    let game =
        GameState::new(request, game_id).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    *state = game;
    let should_start = state.board.side_to_move() != state.player;
    let snapshot = state.public();
    drop(state);
    if should_start {
        start_engine_move(store);
    }
    Ok(Json(snapshot))
}

async fn make_move(
    State(store): State<AppStore>,
    Json(request): Json<MoveRequest>,
) -> Result<Json<PublicState>, (StatusCode, String)> {
    let chess_move = request
        .uci
        .parse::<ChessMove>()
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_string()))?;
    let should_start = {
        let mut state = lock_state(&store);
        state.tick();
        if state.thinking {
            return Err((StatusCode::CONFLICT, "HI is thinking".to_string()));
        }
        if state.result.is_some() {
            return Err((StatusCode::CONFLICT, "game is over".to_string()));
        }
        if state.board.side_to_move() != state.player {
            return Err((StatusCode::CONFLICT, "not your turn".to_string()));
        }
        state
            .apply_move(chess_move)
            .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
        state.avatar_moment = "good".to_string();
        if state.result.is_none() {
            state.thinking = true;
            state.message = line(Moment::Thinking, state.moves.len() / 2).to_string();
            state.avatar_moment = "thinking".to_string();
            true
        } else {
            false
        }
    };
    let snapshot = {
        let mut state = lock_state(&store);
        state.public()
    };
    if should_start {
        start_engine_move(store);
    }
    Ok(Json(snapshot))
}

async fn takeback(
    State(store): State<AppStore>,
) -> Result<Json<PublicState>, (StatusCode, String)> {
    let mut state = lock_state(&store);
    if state.thinking {
        return Err((StatusCode::CONFLICT, "wait for HI to move".to_string()));
    }
    let remove_count = if state.moves.is_empty() {
        0
    } else if state.board.side_to_move() == state.player {
        2.min(state.moves.len())
    } else {
        1
    };
    if remove_count == 0 {
        return Err((StatusCode::BAD_REQUEST, "no move to take back".to_string()));
    }
    let new_length = state.moves.len() - remove_count;
    state.moves.truncate(new_length);
    let initial_fen = state.initial_fen.clone();
    let moves = state.moves.clone();
    let mut board = Board::from_str(&initial_fen)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let mut halfmove_clock = 0;
    let mut hashes = vec![board.get_hash()];
    for chess_move in moves {
        halfmove_clock = halfmove_clock_after(&board, halfmove_clock, chess_move);
        board = board.make_move_new(chess_move);
        hashes.push(board.get_hash());
    }
    state.board = board;
    state.halfmove_clock = halfmove_clock;
    state.hashes = hashes;
    state.result = None;
    state.result_reason = None;
    state.thinking = false;
    state.last_tick = Some(Instant::now());
    state.message = "Ход отменён. Продолжаем.".to_string();
    state.avatar_moment = "good".to_string();
    Ok(Json(state.public()))
}

async fn resign(State(store): State<AppStore>) -> Result<Json<PublicState>, (StatusCode, String)> {
    let mut state = lock_state(&store);
    if state.result.is_some() {
        return Err((StatusCode::CONFLICT, "game is over".to_string()));
    }
    state.result = Some(if state.player == Color::White {
        "0-1".to_string()
    } else {
        "1-0".to_string()
    });
    state.result_reason = Some("resignation".to_string());
    state.thinking = false;
    state.last_tick = None;
    state.message = line(Moment::Defeat, state.moves.len() / 2).to_string();
    state.avatar_moment = "defeat".to_string();
    Ok(Json(state.public()))
}

async fn review(
    State(store): State<AppStore>,
    Json(request): Json<ReviewRequest>,
) -> Result<Json<GameReview>, (StatusCode, String)> {
    let (initial_fen, moves, player) = {
        let state = lock_state(&store);
        (
            state.initial_fen.clone(),
            state
                .moves
                .iter()
                .map(|chess_move| chess_move.to_string())
                .collect::<Vec<_>>()
                .join(" "),
            state.player,
        )
    };
    if moves.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "no moves to review".to_string()));
    }
    let depth = request.depth.clamp(1, 12);
    let parsed_moves: Vec<ChessMove> = moves
        .split_whitespace()
        .map(str::parse::<ChessMove>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let result = tokio::task::spawn_blocking(move || {
        review_game(&initial_fen, &parsed_moves, depth, player)
    })
    .await
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
    .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(result))
}

async fn say(
    State(store): State<AppStore>,
    Query(parameters): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let moment = parameters
        .get("moment")
        .ok_or((StatusCode::BAD_REQUEST, "moment is required".to_string()))?
        .parse::<Moment>()
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let variation = parameters
        .get("variation")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let text = line(moment, variation);
    lock_state(&store).message = text.to_string();
    Ok(Json(serde_json::json!({ "line": text })))
}

fn start_engine_move(store: AppStore) {
    let engine_store = store.clone();
    tokio::spawn(async move {
        let snapshot = {
            let mut state = lock_state(&store);
            state.tick();
            (
                state.game_id,
                state.initial_fen.clone(),
                state
                    .moves
                    .iter()
                    .map(|chess_move| chess_move.to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
                state.white_ms,
                state.black_ms,
                state.increment_ms,
            )
        };
        let (game_id, initial_fen, moves, white_ms, black_ms, increment_ms) = snapshot;
        let position = if moves.is_empty() {
            if initial_fen == START_FEN {
                "startpos".to_string()
            } else {
                format!("fen {initial_fen}")
            }
        } else if initial_fen == START_FEN {
            format!("startpos moves {moves}")
        } else {
            format!("fen {initial_fen} moves {moves}")
        };
        let result = tokio::task::spawn_blocking(move || {
            let mut engine_guard = engine_store
                .engine
                .lock()
                .map_err(|_| "engine lock failed".to_string())?;
            let engine = engine_guard
                .as_mut()
                .ok_or_else(|| "engine is not running".to_string())?;
            engine.go(
                &position,
                white_ms,
                black_ms,
                increment_ms,
                increment_ms,
                Duration::from_secs(30),
            )
        })
        .await;
        let mut state = lock_state(&store);
        if state.game_id != game_id {
            return;
        }
        match result {
            Ok(Ok(Some(chess_move))) => {
                if state.result.is_some() {
                    return;
                }
                state.tick();
                if state.result.is_none() && state.board.legal(chess_move) {
                    let _ = state.apply_move(chess_move);
                    state.thinking = false;
                    if state.result.is_none() {
                        state.message = line(Moment::Good, state.moves.len() / 2).to_string();
                        state.avatar_moment = "good".to_string();
                    }
                } else {
                    state.thinking = false;
                    state.message = "HI не смог сделать ход. Начни новую партию.".to_string();
                    state.avatar_moment = "defeat".to_string();
                }
            }
            Ok(Ok(None)) => {
                state.thinking = false;
                state.message = "HI не нашёл ход.".to_string();
            }
            Ok(Err(error)) => {
                state.thinking = false;
                state.message = error;
                state.avatar_moment = "defeat".to_string();
            }
            Err(error) => {
                state.thinking = false;
                state.message = error.to_string();
                state.avatar_moment = "defeat".to_string();
            }
        }
    });
}

fn lock_state(store: &AppStore) -> std::sync::MutexGuard<'_, GameState> {
    store
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn list_models() -> Result<Vec<ModelInfo>, String> {
    let mut models = Vec::new();
    for (id, name, path) in [
        ("mixed", "HI v3 Mixed", DEFAULT_MODEL),
        ("v3", "HI v3", "models/hi-v3.bpk"),
        ("v2", "HI v2 Legacy", "models/hi-v2.bpk"),
    ] {
        let Ok(metadata) = std::fs::metadata(path) else {
            continue;
        };
        models.push(ModelInfo {
            id: id.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            size_bytes: metadata.len(),
            default: path == DEFAULT_MODEL,
        });
    }
    if models.is_empty() {
        return Err("no HI models found in models/".to_string());
    }
    Ok(models)
}

fn model_exists(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|extension| extension == "bpk")
        && std::path::Path::new(path).is_file()
}

fn color_name(color: Color) -> &'static str {
    if color == Color::White {
        "white"
    } else {
        "black"
    }
}

fn open_url(url: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::{GameState, NewGameRequest};

    #[test]
    fn detects_checkmate_and_stops_the_clock() {
        let mut game = GameState::new(
            NewGameRequest {
                level: 3,
                model: "models/hi-v3-mixed.bpk".to_string(),
                player: "white".to_string(),
                base_ms: 300_000,
                increment_ms: 50,
            },
            1,
        )
        .unwrap();
        for uci in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            game.apply_move(uci.parse().unwrap()).unwrap();
        }
        assert_eq!(game.result.as_deref(), Some("0-1"));
        assert_eq!(game.result_reason.as_deref(), Some("checkmate"));
        assert!(game.last_tick.is_none());
    }

    #[test]
    fn applies_a_legal_move_and_updates_history() {
        let mut game = GameState::new(
            NewGameRequest {
                level: 3,
                model: "models/hi-v3-mixed.bpk".to_string(),
                player: "white".to_string(),
                base_ms: 300_000,
                increment_ms: 50,
            },
            1,
        )
        .unwrap();
        let chess_move = "e2e4".parse().unwrap();
        game.apply_move(chess_move).unwrap();
        assert_eq!(game.moves.len(), 1);
        assert!(game.board.to_string().contains("4P3"));
        assert_eq!(game.white_ms, 300_050);
    }
}
