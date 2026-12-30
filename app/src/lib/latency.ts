// Пороги задержки — общие для колонки и плитки.
export const latencyClass = (ms: number) => (ms < 150 ? "text-success-text" : ms < 400 ? "text-warning-text" : "text-danger-text");
export const latencyBar = (ms: number) => (ms < 150 ? "bg-success" : ms < 400 ? "bg-warning-track" : "bg-danger");
