# HI application integration

HI ships both a UCI engine and a local app server. The included React frontend owns presentation; the Rust app server owns board state, clocks, engine processes, review and personality text.

## Binary and model layout

```text
hi
models/hi-v3-mixed.bpk
models/hi-v3.bpk
models/hi-v2.bpk
logs/
assets/hi-logo.jpg
assets/hi-avatar.jpg
assets/openings.fen
assets/review-example.json
```

The Linux binary expects the model path relative to the application working directory unless `ModelPath` is set to an absolute path. Game logs are written to `logs/` in that same working directory. The packaged launcher changes into its own folder before starting HI, so portable games and logs stay together.

Neural inference uses wgpu/Vulkan. A Vulkan-capable integrated or discrete GPU is recommended. If the model cannot be loaded, HI reports the error and falls back to pure search.

## UCI session

Send commands on stdin and read newline-delimited responses on stdout.

```text
uci
isready
setoption name ModelPath value models/hi-v3-mixed.bpk
setoption name Level value 3
setoption name OpponentElo value 1500
isready
position startpos moves e2e4 e7e5
go movetime 1000
```

Wait for `uciok` after `uci` and `readyok` after each `isready`. After `go`, consume `info` lines until `bestmove`. The application must keep stdin open while a search is active.

Supported levels:

| Level | Intended use |
|---:|---|
| 1 | Beginner-like top-3 policy sampling with depth-3 safety search |
| 2 | Developing player, top-6 policy sampling with depth-3 safety search |
| 3 | Policy-guided search over 8 candidates |
| 4 | Deeper policy-guided search over 8 candidates |
| 5 | Full policy-guided search over 64 candidates |

These are profiles, not guaranteed Elo ratings.

## Built-in app API

Start the local server with `hi app`. The frontend uses same-origin JSON endpoints:

| Method | Endpoint | Purpose |
|---|---|---|
| `GET` | `/api/models` | Available model files |
| `GET` | `/api/state` | Current board, clocks and mode |
| `POST` | `/api/new` | Start a human or AI-vs-AI game |
| `POST` | `/api/move` | Submit a human UCI move |
| `POST` | `/api/takeback` | Undo the last turn |
| `POST` | `/api/resign` | Resign a human game |
| `POST` | `/api/pause` | Pause or resume AI-vs-AI |
| `POST` | `/api/step` | Play one engine move while paused |
| `POST` | `/api/speed` | Change the AI-vs-AI delay |
| `GET` | `/api/logs` | List local game summaries, newest first |
| `GET` | `/api/logs/{id}` | Read one complete local game log |
| `POST` | `/api/review` | Review the current move list and save it to the game log |
| `GET` | `/api/say` | Get an original personality line |

An AI-vs-AI game uses `player: "watch"` and separate side profiles:

```json
{
  "level": 3,
  "model": "models/hi-v3-mixed.bpk",
  "player": "watch",
  "player_name": "AI vs AI",
  "base_ms": 300000,
  "increment_ms": 0,
  "white_level": 2,
  "black_level": 5,
  "white_model": "models/hi-v3.bpk",
  "black_model": "models/hi-v3-mixed.bpk",
  "watch_delay_ms": 350
}
```

In watch mode the server automatically alternates engines. Pausing stops the clock and prevents the next automatic move; `step` forces exactly one move and remains paused.

For human games, `player_name` is optional and is trimmed to 40 characters for the local log and player bar. The server uses `Player` when it is empty and `AI vs AI` for watch mode.

## Local game logs

The server creates `logs/<id>.json` when a game starts and updates it after each move, takeback, result and review. Writes use a temporary file followed by a rename. The log contains:

- player name, mode, level and model paths;
- separate White and Black levels and models for AI-vs-AI;
- initial FEN and complete UCI move list;
- result and result reason when known;
- the full review JSON when analysis has run.

`GET /api/logs` returns summaries with `move_count` and `reviewed`. `GET /api/logs/{id}` returns the complete game. Log IDs are validated before use as file names. The frontend exposes these through **History** and per-game JSON download.

## Game review

After a game, pass the complete UCI move list to the review command:

```bash
hi review \
  --moves "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6" \
  --depth 8 \
  --player white
```

Use `--fen` when the game did not start from the standard position. The command writes one JSON object to stdout and diagnostics to stderr on failure.

Important fields:

| Field | Meaning |
|---|---|
| `moves[].label` | `brilliant`, `great`, `best`, `good`, `inaccuracy`, `mistake` or `blunder` |
| `moves[].best_move` | Engine best move in UCI notation |
| `moves[].alternatives` | Top three analyzed moves with white-perspective scores |
| `moves[].centipawn_loss` | Score lost by the played move |
| `moves[].win_probability_before/after` | White win probability around the move |
| `moves[].evaluation_before/after` | White-perspective evaluation graph values |
| `moves[].missed_win` | Whether a winning continuation was missed |
| `accuracy.white/black` | Estimated accuracy for each side |
| `result` | Final result when known |
| `closing_line` | Original HI closing comment |

`assets/review-example.json` contains a real generated review of Fool's Mate.

The default depth is 8. Lower depths are faster but less reliable. The classifier is heuristic and should be presented as HI's opinion, not as an absolute judgment.

## Personality lines

```bash
hi say --moment blunder --variation 1
```

Supported moments:

- `game-start`
- `thinking`
- `brilliant`
- `best`
- `good`
- `inaccuracy`
- `mistake`
- `blunder`
- `victory`
- `defeat`
- `draw`

`variation` selects one of several original lines. The application should rate-limit reactions and avoid playing a line for every move.

## Avatar states

A simple mapping can be derived from the same moments:

| Moment | Suggested avatar state |
|---|---|
| `game-start`, `good`, `best` | attentive |
| `thinking` | thinking |
| `brilliant` | impressed |
| `inaccuracy`, `mistake` | concerned |
| `blunder` | shocked |
| `victory` | pleased |
| `defeat` | respectful |
| `draw` | neutral |

The current logo can be reused for the first prototype. Animation and voice are application-layer features and are not required by the engine.

## Process lifecycle

- For the built-in app, run one `hi app` server and use its JSON API.
- For direct UCI integration, spawn one HI process per board or match.
- Send `ucinewgame` before a new game.
- Send `stop` only when interrupting an active search.
- The built-in app sends `stop` when its move wait expires, then waits briefly for `bestmove`.
- Send `quit` when closing the application.
- Treat a closed stdout or a nonzero exit code as an engine failure, not as a move.
- Do not expose arbitrary shell commands through the frontend.
