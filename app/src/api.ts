import type { GameLog, GameReview, LogSummary, ModelInfo, PublicState } from './types';

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...init?.headers,
    },
  });
  if (!response.ok) {
    const message = await response.text();
    throw new Error(message || `Request failed: ${response.status}`);
  }
  return response.json() as Promise<T>;
}

export const getModels = () => request<ModelInfo[]>('/api/models');

export const getState = () => request<PublicState>('/api/state');

export const getLogs = () => request<LogSummary[]>('/api/logs');

export const getLog = (id: string) => request<GameLog>(`/api/logs/${encodeURIComponent(id)}`);

export const newGame = (options: {
  level: number;
  model: string;
  player: string;
  player_name?: string;
  base_ms: number;
  increment_ms: number;
  white_level?: number;
  black_level?: number;
  white_model?: string;
  black_model?: string;
  watch_delay_ms?: number;
}) =>
  request<PublicState>('/api/new', {
    method: 'POST',
    body: JSON.stringify(options),
  });

export const sendMove = (uci: string) =>
  request<PublicState>('/api/move', {
    method: 'POST',
    body: JSON.stringify({ uci }),
  });

export const takeback = () =>
  request<PublicState>('/api/takeback', {
    method: 'POST',
  });

export const resign = () =>
  request<PublicState>('/api/resign', {
    method: 'POST',
  });

export const pause = () =>
  request<PublicState>('/api/pause', {
    method: 'POST',
  });

export const step = () =>
  request<PublicState>('/api/step', {
    method: 'POST',
  });

export const speed = (delay_ms: number) =>
  request<PublicState>('/api/speed', {
    method: 'POST',
    body: JSON.stringify({ delay_ms }),
  });

export const reviewGame = (depth: number) =>
  request<GameReview>('/api/review', {
    method: 'POST',
    body: JSON.stringify({ depth }),
  });

export const say = (moment: string, variation: number) =>
  request<{ line: string }>(`/api/say?moment=${encodeURIComponent(moment)}&variation=${variation}`);
