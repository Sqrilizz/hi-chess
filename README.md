<div align="center">
  <img src="assets/hi-logo.jpg" width="420" alt="HI chess engine logo">
</div>

# HI

[![CI](https://github.com/Sqrilizz/hi-chess/actions/workflows/ci.yml/badge.svg)](https://github.com/Sqrilizz/hi-chess/actions/workflows/ci.yml)

**Hi. Pick your level.**

HI is a Rust chess engine that combines Stockfish-style search with a Maia-inspired neural model of human play. It supports five playing levels, from beginner-like move selection to full search.

## Current status

Implemented:

- UCI protocol;
- legal move generation;
- `startpos`, FEN and move history;
- `perft` validation;
- material and positional evaluation;
- alpha-beta search with iterative deepening;
- quiescence search;
- move ordering, killer moves and history heuristic;
- transposition table with exact/lower/upper bounds;
- principal variation search for root and internal alpha-beta nodes;
- depth, node, time and clock limits;
- early `stop`;
- checkmate, stalemate, repetition, fifty-move rule and basic insufficient-material detection;
- a CNN policy + WDL model trained on human games;
- five levels: 1–2 use model sampling with shallow safety search, 3–4 combine the model with deeper search, and 5 use policy-guided full search;
- a local UCI match runner for engine-vs-engine testing.

Not implemented yet:

- a dedicated promotion head;
- multi-position history beyond the last move;
- neural evaluation inside the search;
- multi-threaded search;
- opening book;
- precise Elo calibration.

## Build

```bash
cargo build --release
```

The executable is written to `target/release/hi`.

A stripped Linux x86-64 binary, all three supported models and a portable CachyOS/Arch school package are available in the [HI 0.12.0 release](https://github.com/Sqrilizz/hi-chess/releases/tag/v0.12.0). For the school laptop, download `hi-0.12.0-school-cachyos-x86_64.tar.gz`, unpack the whole folder and run `./start-hi.sh`. The package uses glibc and is intended for CachyOS/Arch x86_64 with Vulkan/Mesa drivers; it is not an Alpine/musl build.

To rebuild the portable package on a compatible system:

```bash
./scripts/package_cachyos.sh
```

The archive is written to `dist/` and includes the executable, models, launcher, checksums, launch instructions and the school-test worksheet.

## Local app

```bash
./target/release/hi app
```

The app opens at `http://127.0.0.1:4173`. It provides a simple dark, English-only Lichess-inspired board, five levels, model selection, player names, clocks, takeback, board flipping, move review, an evaluation graph, the HI avatar and original bot reactions. AI vs AI mode supports separate levels and models for White and Black, automatic play, pause, single-step and speed controls. No account or cloud service is used.

![HI local app](assets/app-preview.png)

Use `--port <port>` to change the local port and `--no-open` to disable automatic browser opening. Keep the `models/` directory next to the executable.

### Local game logs

Every game is written to `logs/` in the folder where HI was started. Logs are created at game start and updated after moves, takebacks, results and reviews. Each JSON file contains the player name, mode, level, models, UCI moves, result, reason and full review when available. **History** lists the saved games, opens their details and downloads individual JSON files. Nothing is uploaded.

For five school testers across all five levels, follow [docs/school-test.md](docs/school-test.md). The same worksheet is included in the portable package as `SCHOOL-TEST.md`.

The frontend source is in `app/`. To rebuild the embedded interface:

```bash
cd app
npm ci
npm run build
cd ..
cargo build --release
```

The production files in `app/dist/` are committed so a normal Cargo build includes the app without requiring Node. With the app server running, the browser smoke test can be repeated with `cd app && npm ci && npm run test:ui`.

## Run as a UCI engine

```bash
./target/release/hi
```

Example session:

```text
uci
isready
position startpos moves e2e4 e7e5
go depth 5
stop
quit
```

After `go`, HI emits `info` lines followed by `bestmove`. The `stop` command ends the current search early. Frontend integration details for UCI, review JSON and personality commands are in [docs/app-integration.md](docs/app-integration.md).

### Neural level options

```text
setoption name UseModel value true
setoption name ModelPath value models/hi-v3-mixed.bpk
setoption name Level value 3
setoption name OpponentElo value 1500
```

| Level | Target profile | Behavior |
|---:|---:|---|
| 1 | ~800 | Samples from the top 3 policy moves with a depth-3 safety filter |
| 2 | ~1100 | Samples from the top 6 policy moves with a depth-3 safety filter |
| 3 | ~1400 | Searches the 8 most likely model candidates |
| 4 | ~1700 | Searches 8 candidates more deeply with a policy-weight bonus |
| 5 | ~2100 | Full search guided by the 64 most likely model moves |

These are target profiles, not guaranteed Elo ratings. If the model is unavailable, HI reports the problem and falls back to Level 5 search.

Supported `go` parameters:

- `depth N`;
- `nodes N`;
- `movetime N` in milliseconds;
- `wtime`, `btime`, `winc`, `binc`, `movestogo`;
- `infinite`;
- `ponder`.

## Perft

```bash
./target/release/hi perft "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1" 4
```

Expected result: `197281`.

## Search benchmark

```bash
./target/release/hi bench --depth 7
```

Runs fixed-depth searches from the starting position, Kiwipete and an endgame position, then reports nodes, elapsed time and NPS.

## Dataset and model training

HI v3 uses rated games from July through October 2026 from [Lichess Standard](https://database.lichess.org/), licensed under CC0. The preparation command accepts repeated `--input` arguments and distributes the requested record limits across all files.

Run the complete streaming dataset and training pipeline:

```bash
./scripts/train_v3.sh
```

The script reads only the beginning of each monthly archive needed for the sampling quota, rather than downloading all 30 GB per month. It creates 2,400,000 training positions and 240,000 validation positions, then trains for four epochs on a discrete GPU.

To train an already prepared dataset:

```bash
./target/release/hi train \
  --train data/train-v3.bin \
  --validation data/validation-v3.bin \
  --output models/hi-v3.bpk \
  --epochs 4 \
  --batch-size 128 \
  --learning-rate 0.001 \
  --device discrete
```

Use `--resume <model.bpk>` to fine-tune an existing v3 checkpoint with a fresh optimizer. The complete mixed 2018/2026 fine-tune used for the default model is available as `./scripts/train_mixed_v3.sh`. Evaluate a checkpoint on a prepared validation set with:

```bash
./target/release/hi evaluate \
  --model models/hi-v3-mixed.bpk \
  --validation data/validation-v3.bin \
  --device discrete
```

The pipeline keeps ratings from 600 to 2200, skips the first 10 plies, samples up to 24 positions per game and splits complete games into train and validation sets in a 9:1 ratio. Policy targets and legal-move masks use the same side-to-move orientation as the input planes. Dataset format v1 is migrated automatically when read; new datasets use format v2.

The current trainer builds the v3 CNN with approximately 2.71 million parameters:

- 23 input channels;
- 64 internal channels;
- 8 residual blocks;
- 1x1 policy bottleneck from 64 to 4 channels;
- 4096-class policy head;
- three-class WDL head.

Training and inference are implemented in Rust. GPU execution uses wgpu/Vulkan. Existing v2 weights remain supported for inference with their original absolute policy coordinates.

Datasets and model weights are ignored by Git and must be generated locally.

### `hi-v3` base quality

Measured on 240,000 held-out modern positions:

- top-1: **43.71%**;
- top-3: **71.33%**;
- WDL: **55.29%**;
- White top-1: **43.39%**;
- Black top-1: **44.04%**.

The base model was trained on 2,400,000 positions from 115,988 games. Its SHA256 is `5dda0c2073dc7659318fa807474f51f2cb8f984131aad83b2b67de6cd61673a5`.

### `hi-v3-mixed` quality

The default model fine-tunes the base checkpoint for two epochs on 1,800,000 positions sampled evenly from July 2018, September 2026 and October 2026.

| Validation | Top-1 | Top-3 | WDL | White top-1 | Black top-1 |
|---|---:|---:|---:|---:|---:|
| Modern 2026 | **45.64%** | **73.18%** | **56.30%** | **45.26%** | **46.03%** |
| Mixed 2018/2026 | **46.13%** | **73.51%** | **57.60%** | **45.84%** | **46.42%** |

The mixed model improved every reported metric over the base checkpoint on both validation sets. On the expanded opening suite it scored 47.5% against Stockfish 2100 versus 40.0% for the base model, and won a direct 100-game Level 5 duel 44-30-26, 59.0%. Its SHA256 is `5565ac9af2ca46c6d9e5b740973cead7aaa8c86cc9a5604fa5fc560d7a749ff6`.

The mixed model is saved as `models/hi-v3-mixed.bpk` and is the default starting with HI 0.11.0. See [benchmarks/calibration.md](benchmarks/calibration.md) for full results.

### Historical `hi-v2` quality

Measured on 96,000 validation positions:

- best epoch: 4;
- top-1 human move accuracy: **37.46%**;
- top-3 human move accuracy: **63.83%**;
- WDL accuracy: **62.72%**;
- validation loss: 2.3525;
- model size: approximately 13 MB.

The model was trained on 960,000 positions from 46,441 games. The best validation epoch was saved in `models/hi-v2.bpk`.

## Inspect model predictions

```bash
./target/release/hi predict \
  --model models/hi-v3-mixed.bpk \
  --fen "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1" \
  --elo 1500 \
  --opponent-elo 1600 \
  --device discrete
```

## Review a game

HI can classify every move after a game and return the result as JSON:

```bash
./target/release/hi review \
  --moves "f2f3 e7e5 g2g4 d8h4" \
  --depth 4 \
  --player white
```

The review includes `brilliant`, `great`, `best`, `good`, `inaccuracy`, `mistake` and `blunder` labels, the best move and alternatives, centipawn loss, win probability, an evaluation graph, per-side accuracy and short original HI comments. `--fen` sets a custom starting position. The default analysis depth is 8; deeper reviews are more accurate but slower.

`Brilliant` is deliberately conservative: it requires a winning best move that is either the only strong option or a material sacrifice. The classifier is inspired by Chess.com-style game review but is not the same proprietary algorithm.

Live original HI reactions are also available to a frontend:

```bash
./target/release/hi say --moment blunder --variation 1
```

Supported moments are `game-start`, `thinking`, `brilliant`, `best`, `good`, `inaccuracy`, `mistake`, `blunder`, `victory`, `defeat` and `draw`.

## Engine matches

HI can play local matches against any UCI engine, including Stockfish:

```bash
./target/release/hi match \
  --opponent engines/Stockfish/src/stockfish \
  --level 3 \
  --games 20 \
  --tc 10+0.1 \
  --hi-elo 1400 \
  --opponent-elo 1400 \
  --opponent-option 'UCI_LimitStrength=true' \
  --opponent-option 'UCI_Elo=1400' \
  --output matches/hi-level3-vs-stockfish1400.tsv
```

The runner alternates colors, pairs opening positions, manages both clocks, detects terminal positions and writes a TSV log with UCI moves. It reports wins, draws, losses, score and a rough Elo update. Small matches are not precise Elo measurements.

Useful options:

- `--level 1..5`;
- `--no-model` for pure-search Level 5;
- `--model <path>`;
- `--games <n>`;
- `--tc <seconds+increment>`;
- `--openings <fen-file>`;
- `--opponent-option Name=Value`;
- `--max-plies <n>`.

A default suite of 59 opening positions is included in `assets/openings.fen`. Engines, match logs, datasets and model weights are ignored by Git.

Example local Stockfish build:

```bash
git clone --depth 1 https://github.com/official-stockfish/Stockfish.git engines/Stockfish
make -C engines/Stockfish/src profile-build ARCH=x86-64-avx512 -j
```

Run all five level calibrations and print a Markdown summary:

```bash
./scripts/calibrate.sh engines/Stockfish/src/stockfish 20 5+0.05 matches/calibration
./scripts/summarize_calibration.py matches/calibration
```

The first 100-game calibration report is available in [benchmarks/calibration.md](benchmarks/calibration.md).

## Verification

```bash
npm --prefix app run build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build --release
```

With the app server running, repeat the browser smoke test with:

```bash
npm --prefix app run test:ui
```

## Project structure

- `src/app.rs` — local app server, game sessions and engine bridge;
- `app/` — React frontend, board UI and review interface;
- `src/uci.rs` — UCI protocol and search management;
- `src/search.rs` — alpha-beta, PVS, quiescence and search limits;
- `src/transposition.rs` — transposition table;
- `src/evaluation.rs` — material and positional evaluation;
- `src/move_order.rs` — move ordering;
- `src/perft.rs` — move-generation validation;
- `src/features.rs` — position, rating and policy encoding;
- `src/dataset.rs` — binary training-record format;
- `src/prepare.rs` — PGN/Zstd to train/validation conversion;
- `src/network.rs` — Burn policy + WDL CNN;
- `src/train.rs` — training, resume and validation;
- `src/review.rs` — move classification and game review;
- `src/personality.rs` — original HI comments and reactions;
- `src/inference.rs` — model loading and prediction;
- `src/hybrid.rs` — policy/search candidate selection;
- `src/level.rs` — playing-level profiles;
- `src/options.rs` — UCI options;
- `src/arena.rs` — local UCI matches, clocks, results and Elo;
- `src/bench.rs` — fixed-depth search benchmark;
- `src/uci_client.rs` — UCI process client;
- `src/main.rs` — CLI and UCI entry point;
- `scripts/calibrate.sh` — five-level Stockfish calibration;
- `scripts/summarize_calibration.py` — Markdown report generator;
- `scripts/package_cachyos.sh` — portable glibc school package;
- `packaging/` — launcher and packaged launch instructions;
- `docs/school-test.md` — five-tester, five-level worksheet.

Move generation uses the MIT-licensed [`chess`](https://github.com/jordanbray/chess) crate. Search, evaluation, UCI, data preparation and the neural network are implemented in this project. Because the project uses `pgn-reader`, HI is distributed under GPL-3.0-or-later.

## Roadmap

- calibrate levels with engine matches;
- add a dedicated promotion head;
- extend position history;
- enlarge the training dataset;
- add neural evaluation to the search;
- tune the transposition table and add multi-threaded search;
- run larger calibrated matches for every HI level.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
