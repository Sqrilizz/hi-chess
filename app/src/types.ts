export type Color = 'white' | 'black';

export interface ModelInfo {
  id: string;
  name: string;
  path: string;
  size_bytes: number;
  default: boolean;
}

export interface PublicState {
  game_id: number;
  initial_fen: string;
  fen: string;
  moves: string[];
  player: Color | 'watch';
  player_name: string;
  mode: 'human' | 'watch';
  log_id: string;
  started_at: number;
  level: number;
  model: string;
  white_level: number;
  black_level: number;
  white_model: string;
  black_model: string;
  paused: boolean;
  watch_delay_ms: number;
  white_ms: number;
  black_ms: number;
  increment_ms: number;
  thinking: boolean;
  result: string | null;
  result_reason: string | null;
  message: string;
  avatar_moment: string;
  turn: Color;
}

export type MoveLabel =
  | 'brilliant'
  | 'great'
  | 'best'
  | 'good'
  | 'inaccuracy'
  | 'mistake'
  | 'blunder';

export interface ReviewAlternative {
  uci: string;
  score_cp: number;
  win_probability: number;
}

export interface ReviewMove {
  ply: number;
  color: Color;
  uci: string;
  fen_before: string;
  fen_after: string;
  best_move: string;
  alternatives: ReviewAlternative[];
  label: MoveLabel;
  centipawn_loss: number;
  win_probability_before: number;
  win_probability_after: number;
  evaluation_before: number;
  evaluation_after: number;
  missed_win: boolean;
  search_depth: number;
  nodes: number;
  comment: string | null;
}

export interface GameReview {
  version: number;
  initial_fen: string;
  player: Color;
  requested_depth: number;
  moves: ReviewMove[];
  accuracy: {
    white: number;
    black: number;
  };
  result: string | null;
  closing_line: string | null;
}

export interface LogSummary {
  id: string;
  started_at: number;
  player_name: string;
  mode: 'human' | 'watch';
  level: number;
  result: string | null;
  result_reason: string | null;
  move_count: number;
  reviewed: boolean;
}

export interface GameLog extends LogSummary {
  model: string;
  white_level: number;
  black_level: number;
  white_model: string;
  black_model: string;
  initial_fen: string;
  moves: string[];
  review: GameReview | null;
}
