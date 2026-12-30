const pad = (n: number) => String(n).padStart(2, "0");

/** ЧЧ:ММ:СС по местному времени. */
export function formatClock(ms: number): string {
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}
