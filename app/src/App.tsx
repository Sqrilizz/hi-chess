import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { Chess, type Square } from 'chess.js';
import { Chessboard } from 'react-chessboard';
import {
  ArrowLeftRight,
  BarChart3,
  ChevronLeft,
  ChevronRight,
  Cpu,
  Download,
  Flag,
  History,
  LoaderCircle,
  MessageCircle,
  Moon,
  Pause,
  Play,
  RotateCcw,
  SkipForward,
  Sun,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import {
  getLog,
  getLogs,
  getModels,
  getState,
  newGame,
  pause,
  resign,
  reviewGame,
  say,
  sendMove,
  speed,
  step,
  takeback,
} from './api';
import type {
  Color,
  GameLog,
  GameReview,
  LogSummary,
  ModelInfo,
  MoveLabel,
  PublicState,
  ReviewMove,
} from './types';

const START_FEN = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';

const levels = [
  { value: 1, name: 'Beginner', note: 'Top-3 policy, safety search' },
  { value: 2, name: 'Learner', note: 'Top-6 policy, careful play' },
  { value: 3, name: 'Club', note: 'Search + human policy' },
  { value: 4, name: 'Strong', note: 'Deeper search, fewer mistakes' },
  { value: 5, name: 'HI', note: 'Full search, 64 candidates' },
];

const timeControls = [
  { label: '3 + 2', base: 180_000, increment: 2_000 },
  { label: '5 + 3', base: 300_000, increment: 3_000 },
  { label: '10 + 0', base: 600_000, increment: 0 },
  { label: '60 minutes', base: 3_600_000, increment: 0 },
];

const labelNames: Record<MoveLabel, string> = {
  brilliant: 'Brilliant',
  great: 'Great',
  best: 'Best',
  good: 'Good',
  inaccuracy: 'Inaccuracy',
  mistake: 'Mistake',
  blunder: 'Blunder',
};

function buildGame(initialFen: string, moves: string[]) {
  const game = new Chess();
  if (initialFen !== START_FEN) game.load(initialFen);
  for (const uci of moves) game.move(uci);
  return game;
}

function formatClock(milliseconds: number) {
  const totalSeconds = Math.max(0, Math.ceil(milliseconds / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
}

function formatScore(score: number) {
  if (score > 0) return `+${(score / 100).toFixed(1)}`;
  return (score / 100).toFixed(1);
}

function materialBalance(game: Chess) {
  const values: Record<string, number> = { p: 1, n: 3, b: 3, r: 5, q: 9, k: 0 };
  let balance = 0;
  for (const row of game.board()) {
    for (const piece of row) {
      if (!piece) continue;
      balance += values[piece.type] * (piece.color === 'w' ? 1 : -1);
    }
  }
  return balance;
}

export default function App() {
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [state, setState] = useState<PublicState | null>(null);
  const [level, setLevel] = useState(3);
  const [model, setModel] = useState('models/hi-v3-mixed.bpk');
  const [playerName, setPlayerName] = useState('Player');
  const [player, setPlayer] = useState<'white' | 'black' | 'random' | 'watch'>('white');
  const [whiteLevel, setWhiteLevel] = useState(3);
  const [blackLevel, setBlackLevel] = useState(5);
  const [whiteModel, setWhiteModel] = useState('models/hi-v3-mixed.bpk');
  const [blackModel, setBlackModel] = useState('models/hi-v3-mixed.bpk');
  const [watchDelay, setWatchDelay] = useState(350);
  const [timeControl, setTimeControl] = useState(1);
  const [orientation, setOrientation] = useState<Color>('white');
  const [selectedSquare, setSelectedSquare] = useState<string | null>(null);
  const [theme, setTheme] = useState<'light' | 'dark'>(() =>
    localStorage.getItem('hi-theme') === 'light' ? 'light' : 'dark',
  );
  const [sound, setSound] = useState(true);
  const [loading, setLoading] = useState(true);
  const [setupOpen, setSetupOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [logs, setLogs] = useState<LogSummary[]>([]);
  const [selectedLog, setSelectedLog] = useState<GameLog | null>(null);
  const [logsLoading, setLogsLoading] = useState(false);
  const [error, setError] = useState('');
  const [review, setReview] = useState<GameReview | null>(null);
  const [reviewDepth, setReviewDepth] = useState(6);
  const [reviewLoading, setReviewLoading] = useState(false);
  const [reviewIndex, setReviewIndex] = useState(0);
  const previousMoveCount = useRef(0);
  const autoReviewedGame = useRef<number | null>(null);
  const audioContext = useRef<AudioContext | null>(null);

  const game = useMemo(
    () => buildGame(state?.initial_fen ?? START_FEN, state?.moves ?? []),
    [state?.initial_fen, state?.moves],
  );
  const history = useMemo(() => game.history({ verbose: true }), [game]);
  const lastMove = history.at(-1);
  const balance = materialBalance(game);
  const whiteAdvantage = Math.max(-8, Math.min(8, balance));

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem('hi-theme', theme);
  }, [theme]);

  useEffect(() => {
    let active = true;
    getModels()
      .then(async (available) => {
        if (!active) return;
        setModels(available);
        const selected = available.find((item) => item.default) ?? available[0];
        if (selected) {
          setModel(selected.path);
          setWhiteModel(selected.path);
          setBlackModel(selected.path);
        }
        const initial = await newGame({
          level: 3,
          model: selected?.path ?? 'models/hi-v3-mixed.bpk',
          player: 'white',
          player_name: playerName,
          base_ms: 300_000,
          increment_ms: 3_000,
        });
        if (active) setState(initial);
      })
      .catch((reason: unknown) => {
        if (active) setError(reason instanceof Error ? reason.message : String(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => {
      getState()
        .then(setState)
        .catch((reason: unknown) =>
          setError(reason instanceof Error ? reason.message : String(reason)),
        );
    }, 200);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!state) return;
    const count = state.moves.length;
    if (count > previousMoveCount.current && sound) playTone();
    previousMoveCount.current = count;
    if (state.game_id > 0 && state.mode === 'human' && state.player !== 'watch' && orientation !== state.player && count === 0) {
      setOrientation(state.player);
    }
  }, [state?.moves.length, state?.game_id, sound]);

  useEffect(() => {
    if (!review) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setReview(null);
    };
    window.addEventListener('keydown', closeOnEscape);
    return () => window.removeEventListener('keydown', closeOnEscape);
  }, [review]);

  useEffect(() => {
    if (!state || state.mode !== 'human' || !state.result || state.moves.length === 0) return;
    if (autoReviewedGame.current === state.game_id) return;
    autoReviewedGame.current = state.game_id;
    void openReview();
  }, [state?.game_id, state?.result, state?.mode]);

  function playTone() {
    try {
      audioContext.current ??= new AudioContext();
      const oscillator = audioContext.current.createOscillator();
      const gain = audioContext.current.createGain();
      oscillator.type = 'sine';
      oscillator.frequency.value = 520;
      gain.gain.setValueAtTime(0.035, audioContext.current.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, audioContext.current.currentTime + 0.08);
      oscillator.connect(gain);
      gain.connect(audioContext.current.destination);
      oscillator.start();
      oscillator.stop(audioContext.current.currentTime + 0.08);
    } catch {
      setSound(false);
    }
  }

  async function startGame() {
    setLoading(true);
    setError('');
    setReview(null);
    setSelectedSquare(null);
    setSetupOpen(false);
    try {
      const selectedTime = timeControls[timeControl];
      const next = await newGame({
        level,
        model,
        player,
        player_name: player === 'watch' ? 'AI vs AI' : playerName,
        base_ms: selectedTime.base,
        increment_ms: selectedTime.increment,
        white_level: whiteLevel,
        black_level: blackLevel,
        white_model: whiteModel,
        black_model: blackModel,
        watch_delay_ms: watchDelay,
      });
      setState(next);
      setOrientation(next.player === 'watch' ? 'white' : next.player);
      previousMoveCount.current = 0;
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setLoading(false);
    }
  }

  function movePiece(from: string, to: string) {
    if (!state || state.mode === 'watch' || state.thinking || state.result) return false;
    try {
      const candidate = buildGame(state.initial_fen, state.moves);
      const move = candidate.move({ from, to, promotion: 'q' });
      if (!move) return false;
      setSelectedSquare(null);
      void sendMove(move.lan)
        .then(setState)
        .catch((reason: unknown) =>
          setError(reason instanceof Error ? reason.message : String(reason)),
        );
      return true;
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      return false;
    }
  }

  async function runAction(action: () => Promise<PublicState>) {
    setError('');
    try {
      setState(await action());
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }

  async function openReview() {
    if (!state?.moves.length) return;
    setReviewLoading(true);
    setError('');
    try {
      const result = await reviewGame(reviewDepth);
      setReview(result);
      setReviewIndex(0);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setReviewLoading(false);
    }
  }

  async function openHistory() {
    setHistoryOpen(true);
    setSelectedLog(null);
    setLogsLoading(true);
    setError('');
    try {
      setLogs(await getLogs());
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setLogsLoading(false);
    }
  }

  async function viewLog(id: string) {
    setLogsLoading(true);
    setError('');
    try {
      setSelectedLog(await getLog(id));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setLogsLoading(false);
    }
  }

  async function refreshLine() {
    if (!state) return;
    try {
      const result = await say(state.avatar_moment, Math.floor(Math.random() * 4));
      setState({ ...state, message: result.line });
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }

  const legalTargets = selectedSquare
    ? game.moves({ square: selectedSquare as Square, verbose: true })
    : [];
  const squareStyles: Record<string, CSSProperties> = {};
  if (lastMove) {
    squareStyles[lastMove.from] = { backgroundColor: 'rgba(246, 205, 75, 0.48)' };
    squareStyles[lastMove.to] = { backgroundColor: 'rgba(246, 205, 75, 0.62)' };
  }
  if (selectedSquare) {
    squareStyles[selectedSquare] = { backgroundColor: 'rgba(246, 205, 75, 0.58)' };
  }
  for (const target of legalTargets) {
    const capture = Boolean(game.get(target.to));
    squareStyles[target.to] = {
      ...squareStyles[target.to],
      ...(capture
        ? { boxShadow: 'inset 0 0 0 5px rgba(20, 30, 20, 0.32)' }
        : {
            backgroundImage:
              'radial-gradient(circle at center, rgba(20, 30, 20, 0.30) 0 21%, transparent 22%)',
            backgroundRepeat: 'no-repeat',
          }),
    };
  }

  function handleSquareClick(square: string | null) {
    if (!square || !state || state.mode === 'watch' || state.thinking || state.result) return;
    if (state.player === 'watch' || game.turn() !== (state.player === 'white' ? 'w' : 'b')) return;
    if (selectedSquare) {
      const target = legalTargets.find((move) => move.to === square);
      if (target) {
        movePiece(selectedSquare, square);
        return;
      }
    }
    if (selectedSquare === square) {
      setSelectedSquare(null);
      return;
    }
    const piece = game.get(square as Square);
    setSelectedSquare(piece?.color === game.turn() ? square : null);
  }

  const topColor: Color = !state
    ? 'black'
    : state.mode === 'watch'
      ? orientation === 'white' ? 'black' : 'white'
      : state.player === 'white' ? 'black' : 'white';
  const bottomColor: Color = topColor === 'white' ? 'black' : 'white';

  function playerMeta(color: Color) {
    if (!state) return { name: 'HI', subtitle: '', clock: 0, avatar: true };
    const human = state.mode === 'human' && state.player === color;
    const level = color === 'white' ? state.white_level : state.black_level;
    return {
      name: human ? state.player_name : `HI · ${level}`,
      subtitle: human ? 'Player' : `Level ${level}`,
      clock: color === 'white' ? state.white_ms : state.black_ms,
      avatar: !human,
    };
  }

  return (
    <div className="app-shell" data-game-id={state?.game_id ?? 0}>
      <header className="topbar">
        <button className="brand" onClick={() => setSetupOpen(true)} aria-label="HI Chess — new game">
          <img src="/hi-avatar.jpg" alt="HI" />
          <strong>HI</strong>
        </button>
        <nav className="main-nav" aria-label="Main navigation">
          <button className="active" onClick={() => setSetupOpen(true)}>Play</button>
          <button onClick={openReview} disabled={!state?.moves.length || reviewLoading}>Review</button>
          <button onClick={openHistory}>History</button>
        </nav>
        <div className="topbar-actions">
          <span className="local-label">Local</span>
          <button className="icon-button" onClick={() => setSound(!sound)} aria-label={sound ? 'Mute sound' : 'Enable sound'}>
            {sound ? <Volume2 size={18} /> : <VolumeX size={18} />}
          </button>
          <button className="icon-button" onClick={() => setTheme(theme === 'light' ? 'dark' : 'light')} aria-label="Change theme">
            {theme === 'light' ? <Moon size={18} /> : <Sun size={18} />}
          </button>
        </div>
      </header>

      <main className="workspace">

        <section className="board-column" aria-label="Chess board">
          {state && (
            <>
              <PlayerBar
                {...playerMeta(topColor)}
                active={state.turn === topColor && !state.result && !(state.mode === 'watch' && state.paused)}
              />
              <div className="board-wrap" data-selected={selectedSquare ?? ''} data-legal={legalTargets.length}>
                <div className="eval-bar" aria-label="Material evaluation">
                  <div className="eval-white" style={{ height: `${50 + whiteAdvantage * 6}%` }} />
                  <span>{balance === 0 ? '0.0' : formatScore(balance * 100)}</span>
                </div>
                <Chessboard
                  options={{
                    position: game.fen(),
                    boardOrientation: orientation,
                    allowDragging: state.mode === 'human' && state.player !== 'watch' && !state.thinking && !state.result && game.turn() === (state.player === 'white' ? 'w' : 'b'),
                    canDragPiece: ({ square }) => typeof square === 'string' && game.moves({ square: square as Square, verbose: true }).length > 0,
                    onPieceDrop: ({ sourceSquare, targetSquare }) =>
                      sourceSquare && targetSquare ? movePiece(sourceSquare, targetSquare) : false,
                    onSquareClick: ({ square }) => handleSquareClick(square),
                    onPieceClick: ({ square }) => handleSquareClick(square),
                    squareStyles,
                    lightSquareStyle: { backgroundColor: '#ebecd0' },
                    darkSquareStyle: { backgroundColor: '#739552' },
                    boardStyle: { borderRadius: '6px', overflow: 'hidden' },
                    animationDurationInMs: 180,
                    showNotation: true,
                  }}
                />
              </div>
              <PlayerBar
                {...playerMeta(bottomColor)}
                active={state.turn === bottomColor && !state.result && !(state.mode === 'watch' && state.paused)}
              />
            </>
          )}

          <div className="board-status" aria-live="polite">
            <span className={`status-dot ${state?.thinking ? 'thinking' : ''}`} />
            {state?.result
              ? `Game over: ${state.result} · ${state.result_reason}`
              : state?.mode === 'watch'
                ? state.paused
                  ? 'Paused'
                  : state.thinking
                    ? 'HI vs HI · thinking'
                    : `HI vs HI · ${state.turn === 'white' ? 'White' : 'Black'} to move`
                : state?.thinking
                  ? 'HI is thinking…'
                  : 'Your move'}
          </div>
          <div className="board-actions">
            <button onClick={() => setOrientation(orientation === 'white' ? 'black' : 'white')}><ArrowLeftRight size={17} /> Flip</button>
            {state?.mode === 'watch' ? (
              <>
                <button onClick={() => runAction(pause)} disabled={!!state.result}>{state.paused ? <Play size={17} /> : <Pause size={17} />} {state.paused ? 'Resume' : 'Pause'}</button>
                <button onClick={() => runAction(step)} disabled={state.thinking || !!state.result}><SkipForward size={17} /> Step</button>
              </>
            ) : (
              <>
                <button onClick={() => runAction(takeback)} disabled={!state?.moves.length || state.thinking || !!state.result}><RotateCcw size={17} /> Takeback</button>
                <button onClick={() => runAction(resign)} disabled={!state || !!state.result}><Flag size={17} /> Resign</button>
              </>
            )}
          </div>
        </section>

        <aside className="game-panel">
          <section className="moves-panel">
            <div className="panel-title"><h2>Moves</h2><span>{state?.moves.length ?? 0}</span></div>
            <div className="move-table">
              {history.length === 0 && <div className="empty-state">{state?.mode === 'watch' ? <>Engines ready.<br />The game starts automatically.</> : <>Make your first move.<br />HI is ready.</>}</div>}
              {Array.from({ length: Math.ceil(history.length / 2) }, (_, row) => (
                <div className="move-row" key={row}>
                  <span className="move-number">{row + 1}.</span>
                  {[history[row * 2], history[row * 2 + 1]].map((move, index) => {
                    const reviewed = review?.moves[row * 2 + index];
                    return (
                      <span className="move-san" key={index}>
                        {move?.san ?? ''}
                        {reviewed && <small className={`move-label label-${reviewed.label}`}>{labelNames[reviewed.label]}</small>}
                      </span>
                    );
                  })}
                </div>
              ))}
            </div>
          </section>

          <div className="side-actions">
            <button className="secondary-button" onClick={() => setSetupOpen(true)}><Play size={17} /> New game</button>
            <button className="primary-button" onClick={openReview} disabled={!state?.moves.length || reviewLoading}>
              {reviewLoading ? <LoaderCircle className="spin" size={17} /> : <BarChart3 size={17} />} Review
            </button>
          </div>

          {state?.mode === 'watch' && (
            <div className="watch-controls">
              <label>
                <span>Speed</span>
                <select value={state.watch_delay_ms} onChange={(event) => runAction(() => speed(Number(event.target.value)))}>
                  <option value={0}>Maximum</option>
                  <option value={200}>Fast</option>
                  <option value={350}>Normal</option>
                  <option value={750}>Slow</option>
                  <option value={1500}>Very slow</option>
                </select>
              </label>
              <span>White: L{state.white_level} · Black: L{state.black_level}</span>
            </div>
          )}

          <section className="coach-card">
            <div className={`avatar avatar-${state?.avatar_moment ?? 'game-start'}`}>
              <img src="/hi-avatar.jpg" alt="HI avatar" />
              <span className="avatar-status" />
            </div>
            <div className="coach-copy">
              <div className="coach-title"><span>HI</span><button onClick={refreshLine} aria-label="Another line"><MessageCircle size={16} /></button></div>
              <p>{state?.message ?? 'Loading the model…'}</p>
            </div>
          </section>

          <div className="model-status">
            <Cpu size={15} />
            <span>{state?.mode === 'watch' ? `HI L${state.white_level} vs HI L${state.black_level}` : models.find((item) => item.path === state?.model)?.name ?? 'HI v3'}</span>
            <span className="model-local">local</span>
          </div>
        </aside>
      </main>

      {error && <div className="toast" role="alert"><span>{error}</span><button onClick={() => setError('')} aria-label="Close"><X size={16} /></button></div>}

      {setupOpen && (
        <SetupModal
          level={level}
          setLevel={setLevel}
          model={model}
          setModel={setModel}
          player={player}
          setPlayer={setPlayer}
          playerName={playerName}
          setPlayerName={setPlayerName}
          whiteLevel={whiteLevel}
          setWhiteLevel={setWhiteLevel}
          blackLevel={blackLevel}
          setBlackLevel={setBlackLevel}
          whiteModel={whiteModel}
          setWhiteModel={setWhiteModel}
          blackModel={blackModel}
          setBlackModel={setBlackModel}
          watchDelay={watchDelay}
          setWatchDelay={setWatchDelay}
          timeControl={timeControl}
          setTimeControl={setTimeControl}
          models={models}
          loading={loading}
          onClose={() => setSetupOpen(false)}
          onStart={startGame}
        />
      )}

      {historyOpen && (
        <HistoryModal
          logs={logs}
          selected={selectedLog}
          loading={logsLoading}
          onClose={() => { setHistoryOpen(false); setSelectedLog(null); }}
          onSelect={viewLog}
          onBack={() => setSelectedLog(null)}
        />
      )}

      {review && (
        <ReviewModal
          review={review}
          depth={reviewDepth}
          setDepth={setReviewDepth}
          onClose={() => setReview(null)}
          onReload={openReview}
          loading={reviewLoading}
          index={reviewIndex}
          setIndex={setReviewIndex}
        />
      )}
    </div>
  );
}

function HistoryModal({
  logs,
  selected,
  loading,
  onClose,
  onSelect,
  onBack,
}: {
  logs: LogSummary[];
  selected: GameLog | null;
  loading: boolean;
  onClose: () => void;
  onSelect: (id: string) => void;
  onBack: () => void;
}) {
  function download(log: GameLog) {
    const blob = new Blob([JSON.stringify(log, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = `hi-${log.id}.json`;
    anchor.click();
    URL.revokeObjectURL(url);
  }

  return (
    <div className="modal-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <section className="history-modal" role="dialog" aria-modal="true" aria-labelledby="history-title">
        <header className="modal-header">
          <div>
            <span className="eyebrow">Local session</span>
            <h2 id="history-title">{selected ? 'Game log' : 'History'}</h2>
          </div>
          <div className="review-tools">
            {selected && <button onClick={onBack}>Back</button>}
            {selected && <button onClick={() => download(selected)}><Download size={17} /> Download</button>}
            <button className="icon-button" onClick={onClose} aria-label="Close history"><X size={20} /></button>
          </div>
        </header>

        {loading ? (
          <div className="history-empty"><LoaderCircle className="spin" size={22} /> Loading…</div>
        ) : selected ? (
          <div className="log-detail">
            <div className="log-summary">
              <div><span>Player</span><strong>{selected.player_name}</strong></div>
              <div><span>Mode</span><strong>{selected.mode === 'watch' ? `AI vs AI · L${selected.white_level}/L${selected.black_level}` : `Level ${selected.level}`}</strong></div>
              <div><span>Model</span><strong>{selected.model.split('/').pop()}</strong></div>
              <div><span>Result</span><strong>{selected.result ?? 'In progress'} {selected.result_reason ? `· ${selected.result_reason}` : ''}</strong></div>
              <div><span>Moves</span><strong>{selected.move_count}</strong></div>
            </div>
            {selected.review && (
              <div className="log-review">
                <div><span>White accuracy</span><strong>{selected.review.accuracy.white.toFixed(1)}</strong></div>
                <div><span>Black accuracy</span><strong>{selected.review.accuracy.black.toFixed(1)}</strong></div>
                <div><span>Blunders</span><strong>{selected.review.moves.filter((move) => move.label === 'blunder').length}</strong></div>
                <div><span>Brilliant</span><strong>{selected.review.moves.filter((move) => move.label === 'brilliant').length}</strong></div>
              </div>
            )}
            <div className="log-path">logs/{selected.id}.json</div>
            <div className="log-moves">
              {Array.from({ length: Math.ceil(selected.moves.length / 2) }, (_, row) => (
                <div key={row}>
                  <span>{row + 1}.</span>
                  <strong>{selected.moves[row * 2] ?? ''}</strong>
                  <strong>{selected.moves[row * 2 + 1] ?? ''}</strong>
                  {selected.review?.moves[row * 2] && <small className={`label-chip label-${selected.review.moves[row * 2].label}`}>{labelNames[selected.review.moves[row * 2].label]}</small>}
                  {selected.review?.moves[row * 2 + 1] && <small className={`label-chip label-${selected.review.moves[row * 2 + 1].label}`}>{labelNames[selected.review.moves[row * 2 + 1].label]}</small>}
                </div>
              ))}
            </div>
          </div>
        ) : logs.length === 0 ? (
          <div className="history-empty">No games yet. Start a game and it will appear here.</div>
        ) : (
          <div className="history-list">
            <div className="history-row history-head"><span>Player</span><span>Mode</span><span>Result</span><span>Moves</span><span>Review</span></div>
            {logs.map((log) => (
              <button className="history-row" key={log.id} onClick={() => onSelect(log.id)}>
                <span>{log.player_name}<small>{new Date(log.started_at * 1000).toLocaleString('en-GB')}</small></span>
                <span>{log.mode === 'watch' ? 'AI vs AI' : `L${log.level}`}</span>
                <span>{log.result ?? 'In progress'}<small>{log.result_reason ?? ''}</small></span>
                <span>{log.move_count}</span>
                <span>{log.reviewed ? 'Done' : '—'}</span>
              </button>
            ))}
          </div>
        )}
        <p className="history-location">JSON files are saved in logs/ in the folder where HI was started.</p>
      </section>
    </div>
  );
}

function SetupModal({
  level,
  setLevel,
  model,
  setModel,
  player,
  setPlayer,
  playerName,
  setPlayerName,
  whiteLevel,
  setWhiteLevel,
  blackLevel,
  setBlackLevel,
  whiteModel,
  setWhiteModel,
  blackModel,
  setBlackModel,
  watchDelay,
  setWatchDelay,
  timeControl,
  setTimeControl,
  models,
  loading,
  onClose,
  onStart,
}: {
  level: number;
  setLevel: (level: number) => void;
  model: string;
  setModel: (model: string) => void;
  player: 'white' | 'black' | 'random' | 'watch';
  setPlayer: (player: 'white' | 'black' | 'random' | 'watch') => void;
  playerName: string;
  setPlayerName: (name: string) => void;
  whiteLevel: number;
  setWhiteLevel: (level: number) => void;
  blackLevel: number;
  setBlackLevel: (level: number) => void;
  whiteModel: string;
  setWhiteModel: (model: string) => void;
  blackModel: string;
  setBlackModel: (model: string) => void;
  watchDelay: number;
  setWatchDelay: (delay: number) => void;
  timeControl: number;
  setTimeControl: (timeControl: number) => void;
  models: ModelInfo[];
  loading: boolean;
  onClose: () => void;
  onStart: () => void;
}) {
  return (
    <div className="modal-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <form className="setup-modal" role="dialog" aria-modal="true" aria-labelledby="setup-title" onSubmit={(event) => { event.preventDefault(); onStart(); }}>
        <header className="setup-header">
          <div><span className="eyebrow">Play HI</span><h2 id="setup-title">New game</h2></div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="Close settings"><X size={20} /></button>
        </header>
        {player !== 'watch' && (
          <>
            <label className="field">
              <span>Your name</span>
              <input value={playerName} maxLength={40} onChange={(event) => setPlayerName(event.target.value)} placeholder="Player" />
            </label>
            <label className="field">
              <span>Level</span>
              <select value={level} onChange={(event) => setLevel(Number(event.target.value))}>
                {levels.map((item) => (
                  <option key={item.value} value={item.value}>{item.value}. {item.name} — {item.note}</option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>Model</span>
              <select value={model} onChange={(event) => setModel(event.target.value)}>
                {models.map((item) => (
                  <option key={item.id} value={item.path}>{item.name}</option>
                ))}
              </select>
            </label>
          </>
        )}
        <div className="field">
          <span>{player === 'watch' ? 'Game mode' : 'Your color'}</span>
          <div className="segmented">
            {(['white', 'random', 'black', 'watch'] as const).map((value) => (
              <button type="button" key={value} className={player === value ? 'active' : ''} onClick={() => setPlayer(value)}>
                {value === 'white' ? 'White' : value === 'black' ? 'Black' : value === 'watch' ? 'AI vs AI' : 'Random'}
              </button>
            ))}
          </div>
        </div>
        {player === 'watch' && (
          <div className="duel-settings">
            <div className="duel-row">
              <strong>White</strong>
              <select value={whiteLevel} onChange={(event) => setWhiteLevel(Number(event.target.value))} aria-label="White level">
                {levels.map((item) => <option key={item.value} value={item.value}>L{item.value} · {item.name}</option>)}
              </select>
              <select value={whiteModel} onChange={(event) => setWhiteModel(event.target.value)} aria-label="White model">
                {models.map((item) => <option key={item.id} value={item.path}>{item.name}</option>)}
              </select>
            </div>
            <div className="duel-row">
              <strong>Black</strong>
              <select value={blackLevel} onChange={(event) => setBlackLevel(Number(event.target.value))} aria-label="Black level">
                {levels.map((item) => <option key={item.value} value={item.value}>L{item.value} · {item.name}</option>)}
              </select>
              <select value={blackModel} onChange={(event) => setBlackModel(event.target.value)} aria-label="Black model">
                {models.map((item) => <option key={item.id} value={item.path}>{item.name}</option>)}
              </select>
            </div>
            <label className="field">
              <span>Delay between moves</span>
              <select value={watchDelay} onChange={(event) => setWatchDelay(Number(event.target.value))}>
                <option value={0}>Maximum</option>
                <option value={200}>Fast</option>
                <option value={350}>Normal</option>
                <option value={750}>Slow</option>
                <option value={1500}>Very slow</option>
              </select>
            </label>
          </div>
        )}
        <label className="field">
          <span>Time control</span>
          <select value={timeControl} onChange={(event) => setTimeControl(Number(event.target.value))}>
            {timeControls.map((item, index) => (
              <option key={item.label} value={index}>{item.label}</option>
            ))}
          </select>
        </label>
        <button className="primary-button setup-play" disabled={loading}>
          {loading ? <LoaderCircle className="spin" size={18} /> : <Play size={18} />} Play
        </button>
        <p className="privacy-note">Local game. No account or cloud.</p>
      </form>
    </div>
  );
}

function PlayerBar({ name, subtitle, clock, active, avatar }: { name: string; subtitle: string; clock: number; active: boolean; avatar: boolean }) {
  return (
    <div className={`player-bar ${active ? 'active' : ''}`}>
      <div className="player-identity">
        {avatar ? <img src="/hi-avatar.jpg" alt="" /> : <div className="human-avatar">{name.slice(0, 2).toUpperCase()}</div>}
        <div><strong>{name}</strong><span>{subtitle}</span></div>
      </div>
      <div className={`clock ${active ? 'running' : ''}`}>{formatClock(clock)}</div>
    </div>
  );
}

function ReviewModal({
  review,
  depth,
  setDepth,
  onClose,
  onReload,
  loading,
  index,
  setIndex,
}: {
  review: GameReview;
  depth: number;
  setDepth: (depth: number) => void;
  onClose: () => void;
  onReload: () => void;
  loading: boolean;
  index: number;
  setIndex: (index: number) => void;
}) {
  const selected = review.moves[index];
  const preview = useMemo(
    () => buildGame(review.initial_fen, review.moves.slice(0, index + 1).map((move) => move.uci)),
    [review, index],
  );
  const previous = index > 0 ? review.moves[index - 1] : null;
  const hasWhiteMoves = review.moves.some((move) => move.color === 'white');
  const hasBlackMoves = review.moves.some((move) => move.color === 'black');

  return (
    <div className="modal-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <section className="review-modal" role="dialog" aria-modal="true" aria-labelledby="review-title">
        <header className="modal-header">
          <div><span className="eyebrow">Game review</span><h2 id="review-title">Game review</h2></div>
          <div className="review-tools">
            <select value={depth} onChange={(event) => setDepth(Number(event.target.value))} aria-label="Review depth">
              <option value={4}>Quick · 4</option>
              <option value={6}>Normal · 6</option>
              <option value={8}>Deep · 8</option>
              <option value={10}>Maximum · 10</option>
            </select>
            <button onClick={onReload} disabled={loading}>{loading ? <LoaderCircle className="spin" size={17} /> : <RotateCcw size={17} />} Refresh</button>
            <button className="icon-button" onClick={onClose} aria-label="Close review"><X size={20} /></button>
          </div>
        </header>

        <div className="accuracy-row">
          <div><span>White</span><strong>{hasWhiteMoves ? review.accuracy.white.toFixed(1) : '—'}</strong></div>
          <div className="review-result">{review.result ?? 'Game in progress'}<small>{review.closing_line}</small></div>
          <div><span>Black</span><strong>{hasBlackMoves ? review.accuracy.black.toFixed(1) : '—'}</strong></div>
        </div>

        <div className="review-content">
          <div className="review-board-column">
            <Chessboard
              options={{
                position: preview.fen(),
                allowDragging: false,
                boardOrientation: 'white',
                lightSquareStyle: { backgroundColor: '#ebecd0' },
                darkSquareStyle: { backgroundColor: '#739552' },
                boardStyle: { borderRadius: '6px', overflow: 'hidden' },
                squareStyles: selected
                  ? {
                      [selected.uci.slice(0, 2)]: { backgroundColor: 'rgba(246, 205, 75, 0.48)' },
                      [selected.uci.slice(2, 4)]: { backgroundColor: 'rgba(246, 205, 75, 0.62)' },
                    }
                  : {},
              }}
            />
            <div className="review-navigation">
              <button onClick={() => setIndex(Math.max(0, index - 1))} disabled={index === 0}><ChevronLeft size={18} /> Previous</button>
              <span>{index + 1} / {review.moves.length}</span>
              <button onClick={() => setIndex(Math.min(review.moves.length - 1, index + 1))} disabled={index === review.moves.length - 1}>Next <ChevronRight size={18} /></button>
            </div>
            {selected && (
              <div className={`move-verdict verdict-${selected.label}`}>
                <span className="verdict-label">{labelNames[selected.label]}</span>
                <strong>{selected.uci}</strong>
                <span>Better: {selected.best_move}</span>
                <span>Loss: {selected.centipawn_loss} cp</span>
                {selected.missed_win && <span className="missed-win">A win was missed</span>}
              </div>
            )}
          </div>

          <div className="review-details">
            <EvalGraph moves={review.moves} selectedIndex={index} onSelect={setIndex} />
            <div className="review-move-list">
              {review.moves.map((move, moveIndex) => (
                <button key={move.ply} className={moveIndex === index ? 'selected' : ''} onClick={() => setIndex(moveIndex)}>
                  <span className="review-ply">{move.ply}.</span>
                  <span className="review-uci">{move.uci}</span>
                  <span className={`label-chip label-${move.label}`}>{labelNames[move.label]}</span>
                  <span className="review-loss">{move.centipawn_loss}</span>
                </button>
              ))}
            </div>
            {selected?.comment && <div className="review-comment"><MessageCircle size={17} /><p>{selected.comment}</p></div>}
            {previous && <div className="review-footnote">White evaluation: {formatScore(previous.evaluation_after)} · depth {selected.search_depth}</div>}
          </div>
        </div>
      </section>
    </div>
  );
}

function EvalGraph({ moves, selectedIndex, onSelect }: { moves: ReviewMove[]; selectedIndex: number; onSelect: (index: number) => void }) {
  const width = 520;
  const height = 150;
  const values = [0, ...moves.map((move) => Math.max(-900, Math.min(900, move.evaluation_after)))];
  const points = values.map((value, index) => {
    const x = (index / Math.max(1, values.length - 1)) * width;
    const y = height / 2 - (value / 900) * (height / 2 - 10);
    return `${x},${y}`;
  });
  const selectedX = (selectedIndex / Math.max(1, values.length - 1)) * width;

  return (
    <div className="eval-graph">
      <div className="panel-title"><h3>Evaluation</h3><span>White</span></div>
      <svg viewBox={`0 0 ${width} ${height}`} role="img" aria-label="Game evaluation graph">
        <rect x="0" y="0" width={width} height={height / 2} fill="var(--graph-white)" />
        <rect x="0" y={height / 2} width={width} height={height / 2} fill="var(--graph-black)" />
        <line x1="0" y1={height / 2} x2={width} y2={height / 2} stroke="var(--border)" />
        <polyline points={points.join(' ')} fill="none" stroke="var(--accent)" strokeWidth="3" strokeLinejoin="round" />
        <line x1={selectedX} y1="0" x2={selectedX} y2={height} stroke="var(--text)" strokeWidth="1" opacity=".35" />
        {moves.map((move, index) => (
          <circle
            key={move.ply}
            cx={(index / Math.max(1, moves.length)) * width}
            cy={height / 2 - (Math.max(-900, Math.min(900, move.evaluation_after)) / 900) * (height / 2 - 10)}
            r="8"
            fill="transparent"
            onClick={() => onSelect(index)}
          />
        ))}
      </svg>
    </div>
  );
}
