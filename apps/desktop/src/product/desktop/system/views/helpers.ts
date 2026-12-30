export function round(value: number, digits = 0) {
  const p = 10 ** digits;
  return Math.round(value * p) / p;
}

export function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

export function barTone(value: number) {
  return value >= 90 ? 'is-danger' : value >= 80 ? 'is-warning' : '';
}

export function formatGB(value: number) {
  if (value >= 1000) return `${(value / 1000).toFixed(1)} TB`;
  if (value > 0 && value < 1) return `${Math.round(value * 1024)} MB`;
  return `${Math.round(value)} GB`;
}

export function formatTraffic(gb: number) {
  if (!gb) return '0 GB';
  if (gb >= 1024) return `${(gb / 1024).toFixed(2)} TB`;
  return `${gb.toFixed(1)} GB`;
}
