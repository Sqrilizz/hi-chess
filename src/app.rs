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
    path::PathBuf,
    str::FromStr,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const DEFAULT_MODEL: &str = "models/hi-v3-mixed.bpk";
const LOGS_DIR: &str = "logs";
const ENGINE_MOVE_TIMEOUT: Duration = Duration::from_secs(30);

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
    pub player_name: Option<String>,
    pub base_ms: u64,
    pub increment_ms: u64,
    pub white_level: Option<u8>,
    pub black_level: Option<u8>,
    pub white_model: Option<String>,
    pub black_model: Option<String>,
    pub watch_delay_ms: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MoveRequest {
    pub uci: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReviewRequest {
    pub depth: u16,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SpeedRequest {
    pub delay_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PublicState {
    pub game_id: u64,
    pub initial_fen: String,
    pub fen: String,
    pub moves: Vec<String>,
    pub player: String,
    pub player_name: String,
    pub mode: String,
    pub log_id: String,
    pub started_at: u64,
    pub level: u8,
    pub model: String,
    pub white_level: u8,
    pub black_level: u8,
    pub white_model: String,
    pub black_model: String,
    pub paused: bool,
    pub watch_delay_ms: u64,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameLog {
    pub id: String,
    pub started_at: u64,
    pub player_name: String,
    pub mode: String,
    pub level: u8,
    pub model: String,
    pub white_level: u8,
    pub black_level: u8,
    pub white_model: String,
    pub black_model: String,
    pub initial_fen: String,
    pub moves: Vec<String>,
    pub result: Option<String>,
    pub result_reason: Option<String>,
    pub review: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LogSummary {
    pub id: String,
    pub started_at: u64,
    pub player_name: String,
    pub mode: String,
    pub level: u8,
    pub result: Option<String>,
    pub result_reason: Option<String>,
    pub move_count: usize,
    pub reviewed: bool,
}

#[derive(Clone, Debug)]
struct GameState {
    game_id: u64,
    log_id: String,
    started_at: u64,
    player_name: String,
    initial_fen: String,
    board: Board,
    hashes: Vec<u64>,
    moves: Vec<ChessMove>,
    halfmove_clock: u16,
    player: Option<Color>,
    level: u8,
    model: String,
    white_level: u8,
    black_level: u8,
    white_model: String,
    black_model: String,
    paused: bool,
    watch_delay_ms: u64,
    watch_scheduled: bool,
    watch_token: u64,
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
            "white" => Some(Color::White),
            "black" => Some(Color::Black),
            "random" => Some(if rand::random() {
                Color::White
            } else {
                Color::Black
            }),
            "watch" => None,
            _ => return Err("player must be white, black, random or watch".to_string()),
        };
        let white_level = request.white_level.unwrap_or(request.level).clamp(1, 5);
        let black_level = request.black_level.unwrap_or(request.level).clamp(1, 5);
        if !(1..=5).contains(&white_level) || !(1..=5).contains(&black_level) {
            return Err("levels must be between 1 and 5".to_string());
        }
        let white_model = request.white_model.unwrap_or_else(|| request.model.clone());
        let black_model = request.black_model.unwrap_or_else(|| request.model.clone());
        let watch_delay_ms = request.watch_delay_ms.unwrap_or(350).min(5_000);
        let started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let player_name = request
            .player_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(if player.is_none() {
                "AI vs AI"
            } else {
                "Player"
            })
            .chars()
            .take(40)
            .collect::<String>();
        let log_id = format!("{started_at}-{game_id}");
        let board = Board::from_str(START_FEN).map_err(|error| error.to_string())?;
        let message = if player.is_none() {
            "HI vs HI. Game on.".to_string()
        } else {
            line(Moment::GameStart, game_id as usize).to_string()
        };
        Ok(Self {
            game_id,
            log_id,
            started_at,
            player_name,
            initial_fen: START_FEN.to_string(),
            board,
            hashes: vec![board.get_hash()],
            moves: Vec::new(),
            halfmove_clock: 0,
            player,
            level: request.level,
            model: request.model,
            white_level,
            black_level,
            white_model,
            black_model,
            paused: false,
            watch_delay_ms,
            watch_scheduled: false,
            watch_token: 0,
            white_ms: request.base_ms,
            black_ms: request.base_ms,
            increment_ms: request.increment_ms,
            last_tick: Some(Instant::now()),
            thinking: false,
            result: None,
            result_reason: None,
            message,
            avatar_moment: "game-start".to_string(),
        })
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(previous) = self.last_tick
            && self.result.is_none()
            && !(self.player.is_none() && self.paused)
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
        self.result_reason = Some("timeout".to_string());
        self.thinking = false;
        self.last_tick = None;
        self.message = line(Moment::Defeat, self.moves.len()).to_string();
        self.avatar_moment = "defeat".to_string();
        if let Err(error) = self.persist_log(None) {
            self.message = format!("{} Log error: {error}", self.message);
        }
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
            let player_won = self.player.is_some_and(|player| {
                (player == Color::White && self.result.as_deref() == Some("1-0"))
                    || (player == Color::Black && self.result.as_deref() == Some("0-1"))
            });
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
            if let Err(error) = self.persist_log(None) {
                self.message = format!("{} Log error: {error}", self.message);
            }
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
            player: self.player.map(color_name).unwrap_or("watch").to_string(),
            player_name: self.player_name.clone(),
            mode: if self.player.is_some() {
                "human".to_string()
            } else {
                "watch".to_string()
            },
            log_id: self.log_id.clone(),
            started_at: self.started_at,
            level: self.level,
            model: self.model.clone(),
            white_level: self.white_level,
            black_level: self.black_level,
            white_model: self.white_model.clone(),
            black_model: self.black_model.clone(),
            paused: self.paused,
            watch_delay_ms: self.watch_delay_ms,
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

    fn as_log(&self, review: Option<serde_json::Value>) -> GameLog {
        GameLog {
            id: self.log_id.clone(),
            started_at: self.started_at,
            player_name: self.player_name.clone(),
            mode: if self.player.is_some() {
                "human".to_string()
            } else {
                "watch".to_string()
            },
            level: self.level,
            model: self.model.clone(),
            white_level: self.white_level,
            black_level: self.black_level,
            white_model: self.white_model.clone(),
            black_model: self.black_model.clone(),
            initial_fen: self.initial_fen.clone(),
            moves: self
                .moves
                .iter()
                .map(|chess_move| chess_move.to_string())
                .collect(),
            result: self.result.clone(),
            result_reason: self.result_reason.clone(),
            review,
        }
    }

    fn persist_log(&self, review: Option<serde_json::Value>) -> Result<(), String> {
        write_log(&self.as_log(review))
    }
}

#[derive(Default)]
struct EngineSlots {
    white: Option<UciEngine>,
    black: Option<UciEngine>,
}

impl EngineSlots {
    fn close_all(&mut self) {
        if let Some(mut engine) = self.white.take() {
            engine.close();
        }
        if let Some(mut engine) = self.black.take() {
            engine.close();
        }
    }

    fn for_color(&mut self, color: Color) -> &mut Option<UciEngine> {
        match color {
            Color::White => &mut self.white,
            Color::Black => &mut self.black,
        }
    }
}

#[derive(Clone)]
pub struct AppStore {
    state: Arc<Mutex<GameState>>,
    engines: Arc<Mutex<EngineSlots>>,
    models: Arc<Vec<ModelInfo>>,
}

impl AppStore {
    fn new() -> Result<Self, String> {
        std::fs::create_dir_all(LOGS_DIR).map_err(|error| error.to_string())?;
        let state = GameState::new(
            NewGameRequest {
                level: 3,
                model: DEFAULT_MODEL.to_string(),
                player: "white".to_string(),
                player_name: None,
                base_ms: 300_000,
                increment_ms: 50,
                white_level: None,
                black_level: None,
                white_model: None,
                black_model: None,
                watch_delay_ms: None,
            },
            0,
        )?;
        Ok(Self {
            state: Arc::new(Mutex::new(state)),
            engines: Arc::new(Mutex::new(EngineSlots::default())),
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
        .route("/api/pause", post(pause))
        .route("/api/step", post(step))
        .route("/api/speed", post(speed))
        .route("/api/logs", get(logs))
        .route("/api/logs/{id}", get(log_detail))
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

async fn logs() -> Result<Json<Vec<LogSummary>>, (StatusCode, String)> {
    let entries = std::fs::read_dir(LOGS_DIR)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let mut summaries = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
        if !entry
            .file_type()
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
            .is_file()
        {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        let contents = std::fs::read_to_string(&path)
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
        let log: GameLog = serde_json::from_str(&contents).map_err(|error| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("{}: {error}", path.display()),
            )
        })?;
        summaries.push(LogSummary {
            id: log.id,
            started_at: log.started_at,
            player_name: log.player_name,
            mode: log.mode,
            level: log.level,
            result: log.result,
            result_reason: log.result_reason,
            move_count: log.moves.len(),
            reviewed: log.review.is_some(),
        });
    }
    summaries.sort_by_key(|summary| std::cmp::Reverse(summary.started_at));
    Ok(Json(summaries))
}

async fn log_detail(Path(id): Path<String>) -> Result<Json<GameLog>, (StatusCode, String)> {
    if id.is_empty()
        || !id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
    {
        return Err((StatusCode::BAD_REQUEST, "invalid log id".to_string()));
    }
    let path = PathBuf::from(LOGS_DIR).join(format!("{id}.json"));
    let contents = std::fs::read_to_string(&path)
        .map_err(|error| (StatusCode::NOT_FOUND, format!("log not found: {error}")))?;
    let log = serde_json::from_str(&contents)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    Ok(Json(log))
}

async fn new_game(
    State(store): State<AppStore>,
    Json(request): Json<NewGameRequest>,
) -> Result<Json<PublicState>, (StatusCode, String)> {
    let preview =
        GameState::new(request.clone(), 0).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    for model in [&preview.model, &preview.white_model, &preview.black_model] {
        if !model_exists(model) {
            return Err((StatusCode::BAD_REQUEST, "model file not found".to_string()));
        }
    }
    let executable = std::env::current_exe()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let mut slots = EngineSlots::default();
    if let Some(player) = preview.player {
        let color = !player;
        let (level, model) = if color == Color::White {
            (preview.white_level, &preview.white_model)
        } else {
            (preview.black_level, &preview.black_model)
        };
        let engine = spawn_configured_engine(&executable, level, model)?;
        *slots.for_color(color) = Some(engine);
    } else {
        let white =
            spawn_configured_engine(&executable, preview.white_level, &preview.white_model)?;
        let black =
            spawn_configured_engine(&executable, preview.black_level, &preview.black_model)?;
        slots.white = Some(white);
        slots.black = Some(black);
    }
    {
        let mut engine_guard = store.engines.lock().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "engine lock failed".to_string(),
            )
        })?;
        engine_guard.close_all();
        *engine_guard = slots;
    }

    let mut state = lock_state(&store);
    let game_id = state.game_id.wrapping_add(1);
    let game =
        GameState::new(request, game_id).map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    *state = game;
    if let Err(error) = state.persist_log(None) {
        state.message = format!("{} Log error: {error}", state.message);
    }
    let should_start = state
        .player
        .is_none_or(|player| state.board.side_to_move() != player);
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
        let Some(player) = state.player else {
            return Err((StatusCode::CONFLICT, "watch mode is active".to_string()));
        };
        if state.board.side_to_move() != player {
            return Err((StatusCode::CONFLICT, "not your turn".to_string()));
        }
        state
            .apply_move(chess_move)
            .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
        state.avatar_moment = "good".to_string();
        let should_start = if state.result.is_none() {
            state.thinking = true;
            state.message = line(Moment::Thinking, state.moves.len() / 2).to_string();
            state.avatar_moment = "thinking".to_string();
            true
        } else {
            false
        };
        if let Err(error) = state.persist_log(None) {
            state.message = format!("{} Log error: {error}", state.message);
        }
        should_start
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
    if state.result.is_some() {
        return Err((StatusCode::CONFLICT, "game is over".to_string()));
    }
    if state.thinking {
        return Err((StatusCode::CONFLICT, "wait for HI to move".to_string()));
    }
    let remove_count = if state.moves.is_empty() {
        0
    } else if state
        .player
        .is_some_and(|player| state.board.side_to_move() == player)
    {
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
    state.watch_scheduled = false;
    state.watch_token = state.watch_token.wrapping_add(1);
    state.last_tick = Some(Instant::now());
    state.message = "Move taken back. Continue.".to_string();
    state.avatar_moment = "good".to_string();
    if let Err(error) = state.persist_log(None) {
        state.message = format!("{} Log error: {error}", state.message);
    }
    let should_start = state.player.is_none() && !state.paused && state.result.is_none();
    let snapshot = state.public();
    drop(state);
    if should_start {
        start_engine_move(store);
    }
    Ok(Json(snapshot))
}

async fn resign(State(store): State<AppStore>) -> Result<Json<PublicState>, (StatusCode, String)> {
    let mut state = lock_state(&store);
    if state.result.is_some() {
        return Err((StatusCode::CONFLICT, "game is over".to_string()));
    }
    let Some(player) = state.player else {
        return Err((
            StatusCode::CONFLICT,
            "cannot resign in watch mode".to_string(),
        ));
    };
    state.result = Some(if player == Color::White {
        "0-1".to_string()
    } else {
        "1-0".to_string()
    });
    state.result_reason = Some("resignation".to_string());
    state.thinking = false;
    state.last_tick = None;
    state.message = line(Moment::Defeat, state.moves.len() / 2).to_string();
    state.avatar_moment = "defeat".to_string();
    if let Err(error) = state.persist_log(None) {
        state.message = format!("{} Log error: {error}", state.message);
    }
    Ok(Json(state.public()))
}

async fn pause(State(store): State<AppStore>) -> Result<Json<PublicState>, (StatusCode, String)> {
    let mut state = lock_state(&store);
    if state.player.is_some() {
        return Err((
            StatusCode::CONFLICT,
            "pause is only available in watch mode".to_string(),
        ));
    }
    state.paused = !state.paused;
    state.watch_scheduled = false;
    state.watch_token = state.watch_token.wrapping_add(1);
    state.message = if state.paused {
        "Paused. Take a closer look.".to_string()
    } else {
        "Continuing.".to_string()
    };
    let game_id = state.game_id;
    let token = state.watch_token;
    let should_start = !state.paused && !state.thinking && state.result.is_none();
    let snapshot = state.public();
    drop(state);
    if should_start {
        schedule_watch_move(store, game_id, 0, token);
    }
    Ok(Json(snapshot))
}

async fn step(State(store): State<AppStore>) -> Result<Json<PublicState>, (StatusCode, String)> {
    let snapshot = {
        let mut state = lock_state(&store);
        if state.player.is_some() {
            return Err((
                StatusCode::CONFLICT,
                "step is only available in watch mode".to_string(),
            ));
        }
        if state.thinking {
            return Err((StatusCode::CONFLICT, "HI is thinking".to_string()));
        }
        if state.result.is_some() {
            return Err((StatusCode::CONFLICT, "game is over".to_string()));
        }
        state.paused = true;
        state.watch_scheduled = false;
        state.watch_token = state.watch_token.wrapping_add(1);
        state.thinking = true;
        state.message = line(Moment::Thinking, state.moves.len() / 2).to_string();
        state.avatar_moment = "thinking".to_string();
        state.public()
    };
    start_engine_move(store);
    Ok(Json(snapshot))
}

async fn speed(
    State(store): State<AppStore>,
    Json(request): Json<SpeedRequest>,
) -> Result<Json<PublicState>, (StatusCode, String)> {
    let mut state = lock_state(&store);
    if state.player.is_some() {
        return Err((
            StatusCode::CONFLICT,
            "speed is only available in watch mode".to_string(),
        ));
    }
    state.watch_delay_ms = request.delay_ms.min(5_000);
    Ok(Json(state.public()))
}

async fn review(
    State(store): State<AppStore>,
    Json(request): Json<ReviewRequest>,
) -> Result<Json<GameReview>, (StatusCode, String)> {
    let (mut log, player) = {
        let state = lock_state(&store);
        (state.as_log(None), state.player.unwrap_or(Color::White))
    };
    let initial_fen = log.initial_fen.clone();
    let moves = log.moves.join(" ");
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
    log.review = Some(
        serde_json::to_value(&result)
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?,
    );
    write_log(&log).map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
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

fn spawn_configured_engine(
    executable: &std::path::Path,
    level: u8,
    model: &str,
) -> Result<UciEngine, (StatusCode, String)> {
    let mut engine = UciEngine::spawn(executable, &[], "HI")
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let opponent_elo = [800, 1_100, 1_400, 1_700, 2_100][(level.clamp(1, 5) - 1) as usize];
    engine
        .handshake(&[
            ("UseModel".to_string(), "true".to_string()),
            ("ModelPath".to_string(), model.to_string()),
            ("Level".to_string(), level.to_string()),
            ("OpponentElo".to_string(), opponent_elo.to_string()),
        ])
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(engine)
}

fn start_engine_move(store: AppStore) {
    let engine_store = store.clone();
    tokio::spawn(async move {
        let snapshot = {
            let mut state = lock_state(&store);
            if state.result.is_some() {
                return;
            }
            state.thinking = true;
            state.watch_scheduled = false;
            state.tick();
            if state.result.is_some() {
                state.thinking = false;
                return;
            }
            (
                state.game_id,
                state.board.side_to_move(),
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
        let (game_id, color, initial_fen, moves, white_ms, black_ms, increment_ms) = snapshot;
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
                .engines
                .lock()
                .map_err(|_| "engine lock failed".to_string())?;
            let engine = engine_guard
                .for_color(color)
                .as_mut()
                .ok_or_else(|| "engine is not running".to_string())?;
            engine.go(
                &position,
                white_ms,
                black_ms,
                increment_ms,
                increment_ms,
                ENGINE_MOVE_TIMEOUT,
            )
        })
        .await;
        let mut state = lock_state(&store);
        if state.game_id != game_id {
            return;
        }
        let next_watch = match result {
            Ok(Ok(Some(chess_move))) => {
                if state.result.is_some() {
                    return;
                }
                state.tick();
                if state.result.is_some() {
                    state.thinking = false;
                    return;
                }
                if state.board.legal(chess_move) {
                    if let Err(error) = state.apply_move(chess_move) {
                        state.thinking = false;
                        state.message = error;
                        state.avatar_moment = "defeat".to_string();
                        None
                    } else {
                        state.thinking = false;
                        if state.result.is_none() {
                            state.message = line(Moment::Good, state.moves.len() / 2).to_string();
                            state.avatar_moment = "good".to_string();
                            if let Err(error) = state.persist_log(None) {
                                state.message = format!("{} Log error: {error}", state.message);
                            }
                            if state.player.is_none() && !state.paused && !state.watch_scheduled {
                                state.watch_scheduled = true;
                                state.watch_token = state.watch_token.wrapping_add(1);
                                Some((game_id, state.watch_delay_ms, state.watch_token))
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                } else {
                    state.thinking = false;
                    state.message = "HI could not move. Start a new game.".to_string();
                    state.avatar_moment = "defeat".to_string();
                    None
                }
            }
            Ok(Ok(None)) => {
                state.thinking = false;
                state.message = "HI found no move.".to_string();
                None
            }
            Ok(Err(error)) => {
                state.thinking = false;
                state.message = error;
                state.avatar_moment = "defeat".to_string();
                None
            }
            Err(error) => {
                state.thinking = false;
                state.message = error.to_string();
                state.avatar_moment = "defeat".to_string();
                None
            }
        };
        drop(state);
        if let Some((game_id, delay, token)) = next_watch {
            schedule_watch_move(store, game_id, delay, token);
        }
    });
}

fn schedule_watch_move(store: AppStore, game_id: u64, delay: u64, token: u64) {
    tokio::spawn(async move {
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        let mut state = lock_state(&store);
        if state.game_id != game_id || state.watch_token != token {
            return;
        }
        state.watch_scheduled = false;
        if state.player.is_none() && !state.paused && !state.thinking && state.result.is_none() {
            drop(state);
            start_engine_move(store);
        }
    });
}

fn lock_state(store: &AppStore) -> std::sync::MutexGuard<'_, GameState> {
    store
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_log(log: &GameLog) -> Result<(), String> {
    std::fs::create_dir_all(LOGS_DIR).map_err(|error| error.to_string())?;
    let path = PathBuf::from(LOGS_DIR).join(format!("{}.json", log.id));
    let temporary = path.with_extension("json.tmp");
    let contents = serde_json::to_vec_pretty(log).map_err(|error| error.to_string())?;
    std::fs::write(&temporary, contents).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, &path).map_err(|error| error.to_string())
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
    use std::time::{Duration, Instant};

    fn request(player: &str) -> NewGameRequest {
        NewGameRequest {
            level: 3,
            model: "models/hi-v3-mixed.bpk".to_string(),
            player: player.to_string(),
            player_name: None,
            base_ms: 300_000,
            increment_ms: 50,
            white_level: None,
            black_level: None,
            white_model: None,
            black_model: None,
            watch_delay_ms: None,
        }
    }

    #[test]
    fn detects_checkmate_and_stops_the_clock() {
        let mut game = GameState::new(request("white"), 1).unwrap();
        for uci in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            game.apply_move(uci.parse().unwrap()).unwrap();
        }
        assert_eq!(game.result.as_deref(), Some("0-1"));
        assert_eq!(game.result_reason.as_deref(), Some("checkmate"));
        assert!(game.last_tick.is_none());
        let path = std::path::PathBuf::from(super::LOGS_DIR).join(format!("{}.json", game.log_id));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn applies_a_legal_move_and_updates_history() {
        let mut game = GameState::new(request("white"), 1).unwrap();
        let chess_move = "e2e4".parse().unwrap();
        game.apply_move(chess_move).unwrap();
        assert_eq!(game.moves.len(), 1);
        assert!(game.board.to_string().contains("4P3"));
        assert_eq!(game.white_ms, 300_050);
    }

    #[test]
    fn pausing_watch_mode_stops_the_clock() {
        let mut game = GameState::new(request("watch"), 1).unwrap();
        game.paused = true;
        game.last_tick = Some(Instant::now() - Duration::from_secs(1));
        let white_ms = game.white_ms;
        let black_ms = game.black_ms;
        game.tick();
        assert_eq!(game.white_ms, white_ms);
        assert_eq!(game.black_ms, black_ms);
    }

    #[test]
    fn finished_game_writes_a_local_log() {
        let mut request = request("white");
        request.player_name = Some("School Tester".to_string());
        let mut game = GameState::new(request, u64::MAX).unwrap();
        for uci in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            game.apply_move(uci.parse().unwrap()).unwrap();
        }
        let path = std::path::PathBuf::from(super::LOGS_DIR).join(format!("{}.json", game.log_id));
        let contents = std::fs::read_to_string(&path).unwrap();
        let log: super::GameLog = serde_json::from_str(&contents).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(log.player_name, "School Tester");
        assert_eq!(log.level, 3);
        assert_eq!(log.model, "models/hi-v3-mixed.bpk");
        assert_eq!(log.result.as_deref(), Some("0-1"));
        assert_eq!(log.moves.len(), 4);
        assert!(log.review.is_none());
    }

    #[test]
    fn watch_mode_keeps_separate_engine_profiles() {
        let mut request = request("watch");
        request.white_level = Some(2);
        request.black_level = Some(5);
        request.white_model = Some("models/hi-v3.bpk".to_string());
        request.black_model = Some("models/hi-v2.bpk".to_string());
        request.watch_delay_ms = Some(750);
        let game = GameState::new(request, 1).unwrap();
        assert!(game.player.is_none());
        assert_eq!(game.white_level, 2);
        assert_eq!(game.black_level, 5);
        assert_eq!(game.white_model, "models/hi-v3.bpk");
        assert_eq!(game.black_model, "models/hi-v2.bpk");
        assert_eq!(game.watch_delay_ms, 750);
    }
}
